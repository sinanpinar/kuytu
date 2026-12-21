"""Registration, recovery and self-service, over HTTP only.

This is the black-box replacement for the retired `test_auth.py` (ADR-070). It asserts what a
*client* can observe: the two-step sign-up (ADR-020), the code challenge's attempt budget, the
recovery flow, and the password/e-mail change paths. Two things are read directly because they are
frozen contracts rather than internals:

* Redis, to prove the pending sign-up stores an **HMAC digest** and never the plaintext code;
* MySQL, to age an account into the pre-verification state the write gate exists for.

Login, refresh rotation and logout are not repeated here — `test_conformance_w1.py` owns them.
"""

from __future__ import annotations

import json
from typing import Any

import httpx
import redis
from sqlalchemy import text
from support import (
    E2E_EMAIL_DOMAIN,
    PASSWORD,
    assert_error,
    login,
    login_tokens,
    register,
    request,
    start_registration,
    unique,
)

NEW_PASSWORD = "BrandNew1!"
WRONG_CODE_A = "000000"
WRONG_CODE_B = "111111"


def _payload(**overrides: Any) -> dict[str, Any]:
    """A valid sign-up body with one field overridden."""
    handle = unique("e2e_reg")
    body: dict[str, Any] = {
        "username": handle,
        "email": f"{handle}@{E2E_EMAIL_DOMAIN}",
        "password": PASSWORD,
        "accept_terms": True,
        "display_name": handle,
    }
    body.update(overrides)
    return body


def _wrong_code(code: str) -> str:
    """A six-digit value that is definitely not ``code``."""
    return WRONG_CODE_A if code != WRONG_CODE_A else WRONG_CODE_B


def _confirm(client: httpx.Client, registration_id: str, code: str) -> httpx.Response:
    return request(
        client,
        "POST",
        "/api/v1/auth/register/confirm",
        json={"registration_id": registration_id, "code": code},
    )


def _resend(client: httpx.Client, registration_id: str) -> httpx.Response:
    return request(
        client,
        "POST",
        "/api/v1/auth/register/resend-code",
        json={"registration_id": registration_id},
    )


def _challenge(redis_client: redis.Redis, registration_id: str) -> dict[str, Any] | None:
    """The stored challenge, or `None` once it expired, was spent or was discarded."""
    raw = redis_client.get(f"registration:{registration_id}")
    return None if raw is None else json.loads(raw)


# ── The two-step sign-up ──────────────────────────────────────────────────


def test_register_starts_a_pending_sign_up_and_writes_nothing_yet(
    client: httpx.Client, redis_client: redis.Redis
) -> None:
    """202 plus a code; no account row and no session until the code is confirmed (ADR-020)."""
    payload = _payload()
    response = request(client, "POST", "/api/v1/auth/register", json=payload)
    assert response.status_code == 202, response.text
    body = response.json()

    assert body["registration_id"]
    assert body["email"] == payload["email"]
    assert body["expires_in_minutes"] >= 1
    assert body["attempts_left"] >= 1
    code = body["verification_code"]
    assert code.isdigit() and len(code) == 6

    # The challenge stores a digest, never the code itself.
    state = _challenge(redis_client, body["registration_id"])
    assert state is not None, "the pending sign-up must live in Redis"
    assert len(str(state["digest"])) == 64, "only an HMAC of the code may be stored"
    assert code not in json.dumps(state), "the plaintext code must never reach Redis"
    assert state["attempts"] == 0
    assert 0 < redis_client.ttl(f"registration:{body['registration_id']}") <= 15 * 60

    # Nothing was reserved: the address cannot sign in yet, and a second attempt still works.
    assert login(client, payload["email"], payload["password"]).status_code == 401
    restarted = request(
        client, "POST", "/api/v1/auth/register", json=_payload(email=payload["email"])
    )
    assert restarted.status_code == 202, restarted.text


def test_confirming_the_code_creates_the_account_and_opens_a_session(
    client: httpx.Client,
) -> None:
    pending = start_registration(client)
    response = _confirm(client, pending["registration_id"], pending["code"])
    assert response.status_code == 201, response.text
    body = response.json()

    assert body["token_type"] == "bearer"
    assert body["access_token"] and body["refresh_token"]
    assert body["user"]["role"] == "user"
    assert "password_hash" not in body["user"]
    assert "email" not in body["user"], "the public schema never exposes the address"

    me = request(client, "GET", "/api/v1/users/me", token=body["access_token"])
    assert me.status_code == 200, me.text
    assert me.json()["email"] == pending["email"]
    assert me.json()["email_verified_at"] is not None, "the address proved itself on sign-up"

    # The code is single use.
    assert_error(_confirm(client, pending["registration_id"], pending["code"]), 400, "INVALID_CODE")


def test_the_session_lifetimes_match_the_configured_settings(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """`expires_in` is derived from ADMIN → Settings, not from a constant in the server.

    Reading the settings over HTTP keeps this black-box: the panel is the same source the server
    uses, so a change there has to show up in the session shape.
    """
    settings = request(client, "GET", "/api/v1/admin/settings", token=admin["token"])
    assert settings.status_code == 200, settings.text
    values = {item["key"]: item["value"] for item in settings.json()["settings"]}

    pending = start_registration(client)
    body = _confirm(client, pending["registration_id"], pending["code"]).json()
    assert body["expires_in"] == int(values["ACCESS_TOKEN_EXPIRE_MINUTES"]) * 60
    assert body["refresh_expires_in"] == int(values["REFRESH_TOKEN_EXPIRE_DAYS"]) * 86400


# ── Validation at sign-up ─────────────────────────────────────────────────


def test_register_rejects_a_duplicate_email(client: httpx.Client) -> None:
    existing = register(client)
    # The address is compared case-insensitively, so an upper-cased copy still collides.
    duplicate = _payload(email=existing["email"].upper())
    response = request(client, "POST", "/api/v1/auth/register", json=duplicate)
    assert_error(response, 409, "EMAIL_TAKEN")


def test_register_rejects_a_duplicate_username(client: httpx.Client) -> None:
    existing = register(client)
    duplicate = _payload(username=existing["username"])
    assert_error(
        request(client, "POST", "/api/v1/auth/register", json=duplicate), 409, "USERNAME_TAKEN"
    )


def test_register_reports_the_email_when_both_values_are_taken(client: httpx.Client) -> None:
    """Both collide: the address is what the reader has to change first, so it wins."""
    existing = register(client)
    duplicate = _payload(username=existing["username"], email=existing["email"])
    response = request(client, "POST", "/api/v1/auth/register", json=duplicate)
    assert_error(response, 409, "EMAIL_TAKEN")
    assert response.json()["error"]["message"] == "This email address is already in use"


def test_register_rejects_a_weak_password(client: httpx.Client) -> None:
    response = request(client, "POST", "/api/v1/auth/register", json=_payload(password="weakpass"))
    assert_error(response, 422, "VALIDATION_ERROR")


def test_register_requires_accepting_the_terms(client: httpx.Client) -> None:
    response = request(
        client, "POST", "/api/v1/auth/register", json=_payload(accept_terms=False)
    )
    assert_error(response, 422, "VALIDATION_ERROR")


def test_register_rejects_an_invalid_username(client: httpx.Client) -> None:
    response = request(client, "POST", "/api/v1/auth/register", json=_payload(username="bad name!"))
    assert_error(response, 422, "VALIDATION_ERROR")
    assert response.json()["error"]["field"] == "username"


def test_register_strips_markup_from_the_display_name(client: httpx.Client) -> None:
    user = register(client, display_name="<script>alert(1)</script>Ali")
    me = request(client, "GET", "/api/v1/users/me", token=user["token"]).json()
    assert me["display_name"] == "Ali"


# ── The terms acceptance is recorded ───────────────────────────────────────


def test_the_terms_version_is_stored_and_returned_by_the_export(
    client: httpx.Client,
) -> None:
    """The sign-up records what was accepted, and the data export has to include it.

    A GDPR access request is answered from the export, so a `null` in that document is a wrong
    answer rather than a cosmetic gap: the reader is told what terms they agreed to.
    """
    user = register(client, prefix="e2e_terms", terms_version="1.0.0")
    response = request(client, "GET", "/api/v1/users/me/export", token=user["token"])
    assert response.status_code == 200, response.text

    profile = response.json()["profile"]
    assert profile["terms_version"] == "1.0.0"
    assert profile["accepted_terms_at"], "the acceptance timestamp must be exported"
    assert profile["updated_at"] >= profile["created_at"]


def test_a_sign_up_without_a_terms_version_stores_the_published_default(
    client: httpx.Client,
) -> None:
    """The field is optional; the fallback is the version the site publishes."""
    user = register(client, prefix="e2e_terms_default")
    profile = request(client, "GET", "/api/v1/users/me/export", token=user["token"]).json()[
        "profile"
    ]
    assert profile["terms_version"] == "1.1.0"




def test_a_wrong_code_burns_attempts_and_then_discards_the_code(
    client: httpx.Client, redis_client: redis.Redis
) -> None:
    pending = start_registration(client)
    wrong = _wrong_code(pending["code"])

    for _ in range(4):
        assert_error(_confirm(client, pending["registration_id"], wrong), 400, "INVALID_CODE")
    assert (_challenge(redis_client, pending["registration_id"]) or {}).get("attempts") == 4

    # The fifth attempt is refused as a lock, and the challenge is gone.
    assert_error(_confirm(client, pending["registration_id"], wrong), 429, "INVALID_CODE")
    assert _challenge(redis_client, pending["registration_id"]) is None, (
        "the code must be discarded once the budget is spent"
    )

    # The real code is worthless afterwards: a new one has to be requested.
    assert_error(_confirm(client, pending["registration_id"], pending["code"]), 400, "INVALID_CODE")


def test_an_expired_code_is_rejected(client: httpx.Client, redis_client: redis.Redis) -> None:
    """Expiry is the TTL alone: deleting the key is exactly what Redis does when it elapses."""
    pending = start_registration(client)
    redis_client.delete(f"registration:{pending['registration_id']}")
    assert_error(_confirm(client, pending["registration_id"], pending["code"]), 400, "INVALID_CODE")


def test_resending_issues_a_new_code_and_resets_the_attempts(
    client: httpx.Client, redis_client: redis.Redis
) -> None:
    pending = start_registration(client)
    old_digest = (_challenge(redis_client, pending["registration_id"]) or {}).get("digest")
    assert_error(
        _confirm(client, pending["registration_id"], _wrong_code(pending["code"])),
        400,
        "INVALID_CODE",
    )

    resent = _resend(client, pending["registration_id"])
    assert resent.status_code == 200, resent.text
    new_code = resent.json()["verification_code"]
    assert new_code and new_code != pending["code"]

    state = _challenge(redis_client, pending["registration_id"]) or {}
    assert state.get("digest") and state.get("digest") != old_digest
    assert state.get("attempts") == 0, "a new code starts with a full budget"

    # The old code is dead, the new one works.
    assert_error(_confirm(client, pending["registration_id"], pending["code"]), 400, "INVALID_CODE")
    assert _confirm(client, pending["registration_id"], new_code).status_code == 201


def test_resending_an_unknown_sign_up_is_rejected(client: httpx.Client) -> None:
    assert_error(_resend(client, "f" * 32), 400, "INVALID_TOKEN")



# ── Recovery: reset by code ───────────────────────────────────────────────


def _request_reset(client: httpx.Client, email: str) -> httpx.Response:
    return request(client, "POST", "/api/v1/auth/request-password-reset", json={"email": email})


def _reset(client: httpx.Client, email: str, code: str, new_password: str) -> httpx.Response:
    return request(
        client,
        "POST",
        "/api/v1/auth/reset-password",
        json={"email": email, "code": code, "new_password": new_password},
    )


def test_password_reset_does_not_reveal_whether_an_account_exists(
    client: httpx.Client,
) -> None:
    known = register(client)
    ghost = _request_reset(client, f"{unique('e2e_ghost')}@{E2E_EMAIL_DOMAIN}")
    real = _request_reset(client, known["email"])

    for response in (ghost, real):
        assert response.status_code == 200, response.text
        assert response.json()["expires_in_minutes"] >= 1

    # An unknown address gets no code at all, so the two answers stay indistinguishable outside
    # production (the development echo is the only difference).
    assert ghost.json()["verification_code"] is None
    assert real.json()["verification_code"] is not None


def test_a_wrong_reset_code_is_rejected(client: httpx.Client) -> None:
    user = register(client)
    sent = _request_reset(client, user["email"]).json()
    assert_error(
        _reset(client, user["email"], _wrong_code(sent["verification_code"]), NEW_PASSWORD),
        400,
        "INVALID_CODE",
    )


def test_a_reset_code_only_works_for_its_own_account(client: httpx.Client) -> None:
    """The digest is bound to the account, so another mailbox cannot spend the code."""
    victim = register(client)
    attacker = register(client)
    code = _request_reset(client, victim["email"]).json()["verification_code"]

    assert_error(
        _reset(client, attacker["email"], code, NEW_PASSWORD), 400, "INVALID_CODE"
    )
    # The attacker's password never changed.
    assert login(client, attacker["email"], attacker["password"]).status_code == 200


def test_resetting_the_password_with_the_code_closes_every_session(
    client: httpx.Client,
) -> None:
    user = register(client)
    second = login_tokens(client, user["email"], user["password"])["refresh_token"]
    code = _request_reset(client, user["email"]).json()["verification_code"]

    reset = _reset(client, user["email"], code, NEW_PASSWORD)
    assert reset.status_code == 200, reset.text

    # Every session that existed before the reset is gone.
    for token in (user["refresh_token"], second):
        assert_error(
            request(client, "POST", "/api/v1/auth/refresh", json={"refresh_token": token}),
            401,
            "UNAUTHORIZED",
        )

    assert login(client, user["email"], user["password"]).status_code == 401
    assert login(client, user["email"], NEW_PASSWORD).status_code == 200

    # Single use: the same code cannot reset the password twice.
    assert_error(
        _reset(client, user["email"], code, "Another1!Pass"), 400, "INVALID_CODE"
    )


# ── Self service: password ────────────────────────────────────────────────


def test_changing_the_password_requires_the_current_one(client: httpx.Client) -> None:
    user = register(client)
    response = request(
        client,
        "POST",
        "/api/v1/auth/change-password",
        token=user["token"],
        json={"current_password": "WrongPassw0rd!", "new_password": NEW_PASSWORD},
    )
    assert_error(response, 401, "UNAUTHORIZED")


def test_changing_the_password_rotates_the_session(client: httpx.Client) -> None:
    user = register(client)
    second = login_tokens(client, user["email"], user["password"])["refresh_token"]

    changed = request(
        client,
        "POST",
        "/api/v1/auth/change-password",
        token=user["token"],
        json={"current_password": user["password"], "new_password": NEW_PASSWORD},
    )
    assert changed.status_code == 200, changed.text
    body = changed.json()
    assert body["access_token"] and body["refresh_token"]
    assert body["user"]["id"] == user["id"]

    # The returned pair works, so this device stays signed in.
    assert request(client, "GET", "/api/v1/users/me", token=body["access_token"]).status_code == 200
    assert (
        request(
            client, "POST", "/api/v1/auth/refresh", json={"refresh_token": body["refresh_token"]}
        ).status_code
        == 200
    )

    # Every session from before the change is gone.
    for token in (user["refresh_token"], second):
        assert_error(
            request(client, "POST", "/api/v1/auth/refresh", json={"refresh_token": token}),
            401,
            "UNAUTHORIZED",
        )

    assert login(client, user["email"], user["password"]).status_code == 401
    assert login(client, user["email"], NEW_PASSWORD).status_code == 200


def test_changing_the_password_requires_a_session(client: httpx.Client) -> None:
    assert_error(
        request(
            client,
            "POST",
            "/api/v1/auth/change-password",
            json={"current_password": PASSWORD, "new_password": NEW_PASSWORD},
        ),
        401,
        "UNAUTHORIZED",
    )


def test_changing_the_password_to_the_same_value_is_rejected(client: httpx.Client) -> None:
    user = register(client)
    response = request(
        client,
        "POST",
        "/api/v1/auth/change-password",
        token=user["token"],
        json={"current_password": user["password"], "new_password": user["password"]},
    )
    assert_error(response, 422, "PASSWORD_UNCHANGED")



# ── Self service: the e-mail address ──────────────────────────────────────


def _start_email_change(
    client: httpx.Client, token: str, target: str, password: str = PASSWORD
) -> httpx.Response:
    return request(
        client,
        "POST",
        "/api/v1/auth/change-email",
        token=token,
        json={"new_email": target, "current_password": password},
    )


def test_changing_the_email_needs_the_password(client: httpx.Client) -> None:
    user = register(client)
    response = _start_email_change(
        client, user["token"], f"{unique('e2e_moved')}@{E2E_EMAIL_DOMAIN}", "WrongPassw0rd!"
    )
    assert_error(response, 401, "UNAUTHORIZED")


def test_changing_the_email_mails_a_code_and_applies_it_only_after_it_matches(
    client: httpx.Client,
) -> None:
    user = register(client)
    target = f"{unique('e2e_moved')}@{E2E_EMAIL_DOMAIN}"

    started = _start_email_change(client, user["token"], target, user["password"])
    assert started.status_code == 202, started.text
    code = started.json()["verification_code"]
    assert code and len(code) == 6

    # The address on the account does not change until the code lands.
    assert (
        request(client, "GET", "/api/v1/users/me", token=user["token"]).json()["email"]
        == user["email"]
    )

    confirmed = request(
        client,
        "POST",
        "/api/v1/auth/change-email/confirm",
        token=user["token"],
        json={"code": code},
    )
    assert confirmed.status_code == 200, confirmed.text
    assert confirmed.json()["email"] == target
    assert confirmed.json()["email_verified_at"] is not None, "the new address proved itself"

    me = request(client, "GET", "/api/v1/users/me", token=user["token"]).json()
    assert me["email"] == target
    # The new address is what signs in now.
    assert login(client, target, user["password"]).status_code == 200
    assert login(client, user["email"], user["password"]).status_code == 401


def test_a_wrong_email_change_code_leaves_the_address_alone(client: httpx.Client) -> None:
    user = register(client)
    target = f"{unique('e2e_moved_bad')}@{E2E_EMAIL_DOMAIN}"
    code = _start_email_change(client, user["token"], target, user["password"]).json()[
        "verification_code"
    ]

    rejected = request(
        client,
        "POST",
        "/api/v1/auth/change-email/confirm",
        token=user["token"],
        json={"code": _wrong_code(code)},
    )
    assert_error(rejected, 400, "INVALID_CODE")
    assert (
        request(client, "GET", "/api/v1/users/me", token=user["token"]).json()["email"]
        == user["email"]
    )


def test_changing_the_email_to_a_taken_address_is_rejected(client: httpx.Client) -> None:
    user = register(client)
    other = register(client)
    assert_error(
        _start_email_change(client, user["token"], other["email"], user["password"]),
        409,
        "EMAIL_TAKEN",
    )


def test_changing_the_email_to_the_same_address_is_rejected(client: httpx.Client) -> None:
    user = register(client)
    assert_error(
        _start_email_change(client, user["token"], user["email"], user["password"]),
        422,
        "EMAIL_UNCHANGED",
    )


def test_the_email_change_requires_a_session(client: httpx.Client) -> None:
    assert_error(
        _start_email_change(client, "", f"{unique('e2e_nosession')}@{E2E_EMAIL_DOMAIN}"),
        401,
        "UNAUTHORIZED",
    )


# ── The verification write gate ───────────────────────────────────────────


def _set_settings(client: httpx.Client, admin: dict[str, Any], **values: str) -> None:
    """Write settings the way the panel does: canonical strings, never Python booleans."""
    response = request(
        client, "PUT", "/api/v1/admin/settings", token=admin["token"], json={"values": values}
    )
    assert response.status_code == 200, response.text


def test_an_unverified_legacy_account_cannot_write_while_the_policy_is_on(
    client: httpx.Client, admin: dict[str, Any], db: Any
) -> None:
    """The gate for accounts that predate verified sign-up: read yes, write no, staff exempt.

    The account is aged with one SQL statement rather than through the product, because no
    endpoint can create an unverified account any more — that is precisely the point.
    """
    user = register(client)
    db.execute(
        text("UPDATE users SET email_verified_at = NULL WHERE id = :id"), {"id": user["id"]}
    )
    db.commit()

    _set_settings(client, admin, EMAIL_VERIFICATION_REQUIRED="true")
    try:
        blocked = request(
            client,
            "POST",
            "/api/v1/stories",
            token=user["token"],
            json={"title": unique("e2e_unverified"), "description": "Should not be created"},
        )
        assert_error(blocked, 403, "EMAIL_NOT_VERIFIED")

        # Reading is never gated, and staff is never blocked.
        assert request(client, "GET", "/api/v1/stories", token=user["token"]).status_code == 200
        assert request(client, "GET", "/api/v1/wallet", token=user["token"]).status_code == 200
        assert (
            request(client, "GET", "/api/v1/moderation/queue", token=admin["token"]).status_code
            == 200
        )
    finally:
        # Restore the policy even when an assertion above failed: every later test depends on it.
        _set_settings(client, admin, EMAIL_VERIFICATION_REQUIRED="false")

