"""The NOWPayments callback path: the IPN signature, both canonical forms, replay, and the re-query.

Black-box replacement for `test_crypto.py` and `test_payment_lifecycle.py` (ADR-070, ADR-076).
Everything is asserted over HTTP against the running server; the *provider* is a stub this process
serves. Two reasons, both load-bearing:

* the test stack is seeded with the **live** merchant row, and its `webhook_secret` is write-only —
  a test cannot read it, so without a secret the test knows, no callback could ever be signed;
* the re-query (`GET /v1/payment/{id}`) is what reduces a verified body to a *fallback*. Proving
  that the provider's answer wins needs a provider whose answer can disagree with the body, which
  only a stub can do.

The stub is reachable because the API and the tests share the Compose network; the fixture hands the
API this container's own address. Nothing here talks to `nowpayments.io`, so the suite stays
deterministic and never mints a live invoice.

**What the fixture changes, and what it puts back.** It saves the integration through the documented
admin endpoint with a stub `base_url`, a test `api_key` and a test `webhook_secret`; at teardown it
switches `enabled` off and restores the canonical base URL. The secrets stay at their test values on
purpose: they are write-only, so no caller can restore the originals, and
`scripts/seed-test-stack.sh` copies the development row again at the start of every run. Leaving the
provider **disabled** is the safe end state — `crypto.spec.ts` then skips itself instead of minting a
live invoice with a test key (ADR-076).
"""

from __future__ import annotations

import hashlib
import hmac
import json
import socket
import threading
import uuid
from collections.abc import Iterator
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any

import httpx
import pytest
from support import assert_error, register, request

# The secret the stub configures, and the key the API must present to it.
SECRET = f"e2e_ipn_{uuid.uuid4().hex[:12]}"
API_KEY = "e2e_stub_api_key"
CANONICAL_BASE_URL = "https://api.nowpayments.io"


# ── The provider stub ─────────────────────────────────────────────────────


class _Stub:
    """What `api.nowpayments.io` answers, and a record of what it was asked.

    Only the two calls this provider makes exist: `/v1/invoice` (minting the hosted checkout) and
    `/v1/payment/{id}` (the authoritative re-query). A payment the test has not placed in `payments`
    answers 404, which is how the provider answers for an invoice nobody paid — and that 404 is what
    makes the verified body a fallback rather than the source of truth.
    """

    def __init__(self) -> None:
        self.payments: dict[str, dict[str, Any]] = {}
        self.invoices: list[str] = []
        self.invoice_requests: list[dict[str, Any]] = []
        self.api_keys: list[str] = []
        self._server = ThreadingHTTPServer(("0.0.0.0", 0), self._handler())
        self._thread = threading.Thread(target=self._server.serve_forever, daemon=True)
        self._thread.start()

    @property
    def port(self) -> int:
        return int(self._server.server_address[1])

    def close(self) -> None:
        self._server.shutdown()
        self._server.server_close()
        self._thread.join(timeout=5)

    def _handler(self) -> type[BaseHTTPRequestHandler]:
        stub = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *args: Any) -> None:  # noqa: ARG002 — silence the access log
                return

            def _send(self, status: int, payload: dict[str, Any]) -> None:
                raw = json.dumps(payload).encode()
                self.send_response(status)
                self.send_header("content-type", "application/json")
                self.send_header("content-length", str(len(raw)))
                self.end_headers()
                self.wfile.write(raw)

            def do_POST(self) -> None:
                length = int(self.headers.get("content-length") or 0)
                body = json.loads(self.rfile.read(length) or b"{}")
                stub.api_keys.append(self.headers.get("x-api-key") or "")
                if self.path == "/v1/invoice":
                    invoice_id = f"inv_{uuid.uuid4().hex[:12]}"
                    stub.invoices.append(invoice_id)
                    stub.invoice_requests.append(body)
                    self._send(
                        200,
                        {
                            "id": invoice_id,
                            "invoice_url": f"https://nowpayments.io/payment/?iid={invoice_id}",
                        },
                    )
                    return
                self._send(404, {"message": "not found"})

            def do_GET(self) -> None:
                prefix = "/v1/payment/"
                if self.path.startswith(prefix):
                    payment_id = self.path[len(prefix) :]
                    payload = stub.payments.get(payment_id)
                    if payload is None:
                        self._send(404, {"message": "not found"})
                        return
                    self._send(200, payload)
                    return
                self._send(404, {"message": "not found"})

        return Handler



@pytest.fixture(scope="module")
def provider(client: httpx.Client, admin: dict[str, Any]) -> Iterator[dict[str, Any]]:
    """Point the integration at the stub, with a secret this test knows."""
    stub = _Stub()
    try:
        own_ip = socket.gethostbyname(socket.gethostname())
        base_url = f"http://{own_ip}:{stub.port}"
        # The list is the only read path: a single integration has PUT and POST /test, no GET.
        listed = request(client, "GET", "/api/v1/admin/integrations", token=admin["token"])
        assert listed.status_code == 200, listed.text
        assert "nowpayments" in {item["service"] for item in listed.json()}

        put = request(
            client,
            "PUT",
            "/api/v1/admin/integrations/nowpayments",
            token=admin["token"],
            json={
                "enabled": True,
                "base_url": base_url,
                "api_key": API_KEY,
                "webhook_secret": SECRET,
                "request_timeout_seconds": 2,
            },
        )
        assert put.status_code == 200, put.text
        assert put.json()["enabled"] is True
        assert put.json()["webhook_secret"]["configured"] is True

        yield {"stub": stub, "base_url": base_url}
    finally:
        # Disabled, not restored-to-live: a test key must never reach the real provider.
        request(
            client,
            "PUT",
            "/api/v1/admin/integrations/nowpayments",
            token=admin["token"],
            json={
                "enabled": False,
                "base_url": CANONICAL_BASE_URL,
                "request_timeout_seconds": 15,
            },
        )
        stub.close()


# ── Signing and delivery ──────────────────────────────────────────────────


def _canonical(payload: dict[str, Any], *, spaced: bool) -> bytes:
    """Python's `json.dumps(sort_keys=True)` in either separator style — the wire format itself.

    Written out here rather than imported from the server: reproducing the bytes a real provider
    signs is what proves the server still accepts them (ADR-060 froze this format).
    """
    separators = (", ", ": ") if spaced else (",", ":")
    return json.dumps(payload, sort_keys=True, separators=separators).encode()


def _sign(payload: dict[str, Any], *, spaced: bool = False) -> str:
    return hmac.new(SECRET.encode(), _canonical(payload, spaced=spaced), hashlib.sha512).hexdigest()


def _deliver(
    client: httpx.Client,
    payload: dict[str, Any],
    *,
    spaced: bool = False,
    signature: str | None = None,
    body: bytes | None = None,
) -> httpx.Response:
    """POST one callback. `signature` overrides the header; `body` overrides the raw bytes."""
    raw = body if body is not None else json.dumps(payload).encode()
    headers = {"content-type": "application/json"}
    if signature != "":
        headers["x-nowpayments-sig"] = signature or _sign(payload, spaced=spaced)
    return client.post("/api/v1/webhooks/nowpayments", content=raw, headers=headers)



# ── Orders and reads ──────────────────────────────────────────────────────


def _crypto_order(client: httpx.Client, token: str, coins: int = 500) -> dict[str, Any]:
    """A coin order whose checkout is minted by the stub, never by the real provider."""
    response = request(
        client,
        "POST",
        "/api/v1/orders",
        token=token,
        json={
            "order_type": "coin_purchase",
            "coins": coins,
            "provider": "nowpayments",
            "idempotency_key": uuid.uuid4().hex,
        },
    )
    assert response.status_code == 201, response.text
    return response.json()


def _payload(
    order: dict[str, Any], payment_id: str, status: str, **extra: Any
) -> dict[str, Any]:
    """One IPN body in the provider's own shape."""
    payload: dict[str, Any] = {
        "invoice_id": order["order"]["provider_order_id"],
        "order_id": str(order["order"]["id"]),
        "payment_id": payment_id,
        "payment_status": status,
        "price_amount": 5.0,
        "pay_amount": 5.0,
        "actually_paid": 5.0,
    }
    payload.update(extra)
    return payload


def _order(client: httpx.Client, order_id: int, token: str) -> dict[str, Any]:
    response = request(client, "GET", f"/api/v1/orders/{order_id}", token=token)
    assert response.status_code == 200, response.text
    return response.json()


def _balance(client: httpx.Client, token: str) -> int:
    return int(request(client, "GET", "/api/v1/wallet", token=token).json()["balance"])


# ── The checkout the integration mints ────────────────────────────────────


def test_the_checkout_is_minted_at_the_configured_provider(
    client: httpx.Client, provider: dict[str, Any]
) -> None:
    """The invoice comes from `base_url`, with the configured key — not from the live account."""
    stub: _Stub = provider["stub"]
    user = register(client, prefix="e2e_ipn")
    before = len(stub.invoice_requests)

    checkout = _crypto_order(client, user["token"], coins=250)
    order = checkout["order"]

    assert order["provider"] == "nowpayments"
    assert order["status"] == "pending"
    assert order["provider_order_id"] in stub.invoices
    assert checkout["checkout_url"] == (
        f"https://nowpayments.io/payment/?iid={order['provider_order_id']}"
    )

    sent = stub.invoice_requests[before:]
    assert len(sent) == 1
    assert stub.api_keys[-1] == API_KEY
    assert sent[0]["order_id"] == str(order["id"])
    assert sent[0]["price_amount"] == order["amount"]


# ── The signature gate ────────────────────────────────────────────────────


def test_an_unsigned_or_wrongly_signed_callback_is_refused(
    client: httpx.Client, provider: dict[str, Any]
) -> None:
    """Nothing may move before the signature matches — no event row, no coins, no status."""
    user = register(client, prefix="e2e_ipn")
    order = _crypto_order(client, user["token"])
    payment_id = f"pay_{uuid.uuid4().hex[:10]}"
    payload = _payload(order, payment_id, "finished")

    missing = _deliver(client, payload, signature="")
    assert_error(missing, 401, "UNAUTHORIZED")

    wrong = _deliver(client, payload, signature="0" * 128)
    assert_error(wrong, 401, "UNAUTHORIZED")

    # A signature over a *different* body is just as wrong as a fabricated one.
    tampered = _payload(order, payment_id, "finished", actually_paid=99.0)
    swapped = _deliver(client, payload, signature=_sign(tampered))
    assert_error(swapped, 401, "UNAUTHORIZED")

    assert _order(client, order["order"]["id"], user["token"])["status"] == "pending"
    assert _balance(client, user["token"]) == 0



# ── Crediting: once, and only once ────────────────────────────────────────


def test_a_signed_callback_credits_exactly_once_and_the_replay_is_a_duplicate(
    client: httpx.Client, provider: dict[str, Any]
) -> None:
    """An invoice nobody paid has no payment to re-query, so the verified body is what settles it."""
    user = register(client, prefix="e2e_ipn")
    order = _crypto_order(client, user["token"], coins=500)
    payment_id = f"pay_{uuid.uuid4().hex[:10]}"
    payload = _payload(order, payment_id, "finished")

    delivered = _deliver(client, payload)
    assert delivered.status_code == 200, delivered.text
    body = delivered.json()
    assert body["status"] == "processed"
    assert body["duplicate"] is False
    assert body["provider"] == "nowpayments"
    assert body["order_id"] == order["order"]["id"]
    assert body["event_id"] == f"{payment_id}:finished"

    assert _balance(client, user["token"]) == 500
    paid = _order(client, order["order"]["id"], user["token"])
    assert paid["status"] == "paid"
    assert paid["provider_payment_id"] == payment_id
    assert paid["provider_status"] == "paid"
    assert paid["paid_at"] is not None
    assert paid["requires_review"] is False

    # The same (payment, status) again: acknowledged, recorded as a duplicate, nothing credited.
    replay = _deliver(client, payload)
    assert replay.status_code == 200, replay.text
    assert replay.json()["duplicate"] is True
    assert replay.json()["status"] == "duplicate"
    assert replay.json()["order_id"] is None
    assert _balance(client, user["token"]) == 500

    # A resent callback with a *different* body but the same state is still the same event.
    resent = _deliver(client, _payload(order, payment_id, "finished", actually_paid=5.0))
    assert resent.json()["duplicate"] is True
    assert _balance(client, user["token"]) == 500


def test_the_signature_is_over_the_canonical_body_in_both_separator_styles(
    client: httpx.Client, provider: dict[str, Any]
) -> None:
    """The raw bytes are irrelevant; the *canonical* serialisation is what is signed.

    NOWPayments' own signer may emit `", "`/`": "` or the compact separators, and a merchant cannot
    choose, so both must verify. The body sent here is deliberately pretty-printed for the compact
    case: it proves the server re-canonicalises rather than hashing what arrived.
    """
    user = register(client, prefix="e2e_ipn")
    first = _crypto_order(client, user["token"], coins=100)
    second = _crypto_order(client, user["token"], coins=200)

    compact_id = f"pay_{uuid.uuid4().hex[:10]}"
    compact = _payload(first, compact_id, "finished")
    pretty = json.dumps(compact, indent=2).encode()
    pretty_delivery = _deliver(
        client, compact, body=pretty, signature=_sign(compact, spaced=False)
    )
    assert pretty_delivery.status_code == 200, pretty_delivery.text
    assert pretty_delivery.json()["status"] == "processed"

    spaced_id = f"pay_{uuid.uuid4().hex[:10]}"
    spaced = _payload(second, spaced_id, "finished")
    assert _sign(spaced, spaced=True) != _sign(spaced, spaced=False), "the two forms differ"
    spaced_delivery = _deliver(client, spaced, spaced=True)
    assert spaced_delivery.status_code == 200, spaced_delivery.text
    assert spaced_delivery.json()["status"] == "processed"

    assert _balance(client, user["token"]) == 300


# ── The provider's answer wins ────────────────────────────────────────────


def test_the_provider_answer_wins_over_a_stale_pending_body(
    client: httpx.Client, provider: dict[str, Any]
) -> None:
    """The callback says `waiting`; the invoice was actually paid. The coins follow the provider."""
    stub: _Stub = provider["stub"]
    user = register(client, prefix="e2e_ipn")
    order = _crypto_order(client, user["token"], coins=400)
    payment_id = f"pay_{uuid.uuid4().hex[:10]}"

    # This payment really exists, and it is finished.
    stub.payments[payment_id] = {
        "payment_id": payment_id,
        "payment_status": "finished",
        "pay_amount": 5.0,
        "actually_paid": 5.0,
    }

    stale = _payload(order, payment_id, "waiting")
    delivered = _deliver(client, stale)
    assert delivered.status_code == 200, delivered.text
    assert delivered.json()["status"] == "processed"

    # The body alone would have left the order pending; the re-query paid it.
    assert _balance(client, user["token"]) == 400
    assert _order(client, order["order"]["id"], user["token"])["status"] == "paid"


def test_a_stale_paid_body_cannot_pay_an_unpaid_invoice(
    client: httpx.Client, provider: dict[str, Any]
) -> None:
    """The mirror image: the body claims `finished`, the provider says `waiting`. Nothing is paid.

    This is the half that matters for money — a body is attacker-supplied once a secret leaks, so a
    re-query that *downgrades* is what keeps a forged `finished` from minting coins.
    """
    stub: _Stub = provider["stub"]
    user = register(client, prefix="e2e_ipn")
    order = _crypto_order(client, user["token"], coins=700)
    payment_id = f"pay_{uuid.uuid4().hex[:10]}"
    stub.payments[payment_id] = {
        "payment_id": payment_id,
        "payment_status": "waiting",
        "pay_amount": 5.0,
        "actually_paid": 0.0,
    }

    delivered = _deliver(client, _payload(order, payment_id, "finished"))
    assert delivered.status_code == 200, delivered.text
    # Acknowledged (so the provider stops redelivering) but not paid.
    assert delivered.json()["status"] == "processed"

    current = _order(client, order["order"]["id"], user["token"])
    assert current["status"] == "pending"
    assert current["provider_status"] == "pending"
    assert current["paid_at"] is None
    assert _balance(client, user["token"]) == 0


def test_a_partial_payment_is_refused_and_flagged_for_review(
    client: httpx.Client, provider: dict[str, Any]
) -> None:
    """Underpayment delivers nothing and asks a human: the payer's coins are not ours to keep."""
    user = register(client, prefix="e2e_ipn")
    order = _crypto_order(client, user["token"], coins=300)
    payment_id = f"pay_{uuid.uuid4().hex[:10]}"

    delivered = _deliver(client, _payload(order, payment_id, "partially_paid"))
    assert delivered.status_code == 200, delivered.text
    assert delivered.json()["status"] == "processed"

    current = _order(client, order["order"]["id"], user["token"])
    assert current["status"] == "failed"
    assert current["provider_status"] == "partial"
    assert current["requires_review"] is True
    assert "partial" in (current["payment_note"] or "").lower()
    assert _balance(client, user["token"]) == 0


def test_an_expired_invoice_closes_the_order(
    client: httpx.Client, provider: dict[str, Any]
) -> None:
    user = register(client, prefix="e2e_ipn")
    order = _crypto_order(client, user["token"], coins=120)
    payment_id = f"pay_{uuid.uuid4().hex[:10]}"

    delivered = _deliver(client, _payload(order, payment_id, "expired"))
    assert delivered.status_code == 200, delivered.text
    assert delivered.json()["status"] == "processed"

    current = _order(client, order["order"]["id"], user["token"])
    assert current["status"] == "expired"
    assert current["provider_status"] == "expired"
    assert _balance(client, user["token"]) == 0


def test_a_payment_that_settles_an_expired_invoice_is_flagged_late(
    client: httpx.Client, provider: dict[str, Any], admin: dict[str, Any]
) -> None:
    """`payment_flag=late` answers the order that expired and was paid anyway (ADR-111).

    This is the one flag that could not be derived after the fact: `mark_paid` overwrites both
    `status` and `provider_status`, so the moment the provider had already expired the invoice is
    lost unless it is recorded as it happens. `orders.late_payment` is that record, and the admin
    filter is the only reader — which is why the whole round trip is asserted here rather than by
    writing the column directly.
    """
    stub: _Stub = provider["stub"]
    user = register(client, prefix="e2e_ipn")
    order = _crypto_order(client, user["token"], coins=150)
    order_id = order["order"]["id"]
    payment_id = f"pay_{uuid.uuid4().hex[:10]}"

    expired = _deliver(client, _payload(order, payment_id, "expired"))
    assert expired.status_code == 200, expired.text
    assert _order(client, order_id, user["token"])["status"] == "expired"

    # The payment lands after the invoice expired. The stub knows it now, so the re-query agrees
    # with the body instead of downgrading it.
    stub.payments[payment_id] = {
        "payment_id": payment_id,
        "payment_status": "finished",
        "pay_amount": 5.0,
        "actually_paid": 5.0,
    }
    settled = _deliver(client, _payload(order, payment_id, "finished"))
    assert settled.status_code == 200, settled.text
    assert settled.json()["status"] == "processed"

    current = _order(client, order_id, user["token"])
    assert current["status"] == "paid"
    assert _balance(client, user["token"]) == 150

    late = request(
        client,
        "GET",
        "/api/v1/admin/orders",
        params={"payment_flag": "late", "user_id": user["id"]},
        token=admin["token"],
    )
    assert late.status_code == 200, late.text
    assert order_id in {item["id"] for item in late.json()}


def test_a_verified_event_for_an_unknown_order_is_acknowledged(
    client: httpx.Client, provider: dict[str, Any]
) -> None:
    """A signed event we cannot place is `ignored`, not a 404 the provider would retry forever."""
    user = register(client, prefix="e2e_ipn")
    payment_id = f"pay_{uuid.uuid4().hex[:10]}"
    payload = {
        "invoice_id": f"inv_{uuid.uuid4().hex[:12]}",
        "payment_id": payment_id,
        "payment_status": "finished",
        "pay_amount": 5.0,
        "actually_paid": 5.0,
    }

    delivered = _deliver(client, payload)
    assert delivered.status_code == 200, delivered.text
    assert delivered.json()["status"] == "ignored"
    assert delivered.json()["duplicate"] is False
    assert delivered.json()["order_id"] is None
    assert _balance(client, user["token"]) == 0


def test_a_callback_without_a_payment_id_is_refused(
    client: httpx.Client, provider: dict[str, Any]
) -> None:
    """The re-query needs the id, so a body without one is unsignable work: 422, named field."""
    payload = {"invoice_id": "inv_missing_id", "payment_status": "finished", "pay_amount": 5.0}
    response = _deliver(client, payload)
    assert_error(response, 422, "VALIDATION_ERROR")
    assert response.json()["error"].get("field") == "payment_id"


def test_a_refund_after_payment_never_credits_again(
    client: httpx.Client, provider: dict[str, Any]
) -> None:
    """A refunded invoice is a money decision for an admin, not a second ledger entry."""
    user = register(client, prefix="e2e_ipn")
    order = _crypto_order(client, user["token"], coins=200)
    payment_id = f"pay_{uuid.uuid4().hex[:10]}"

    paid = _deliver(client, _payload(order, payment_id, "finished"))
    assert paid.json()["status"] == "processed"
    assert _balance(client, user["token"]) == 200

    refunded = _deliver(client, _payload(order, payment_id, "refunded"))
    assert refunded.status_code == 200, refunded.text
    assert refunded.json()["status"] == "processed"
    assert refunded.json()["event_id"] == f"{payment_id}:refunded"

    current = _order(client, order["order"]["id"], user["token"])
    assert current["status"] == "paid", "the coins stay; a clawback is an admin decision"
    assert _balance(client, user["token"]) == 200


def test_an_unknown_provider_is_not_found(client: httpx.Client) -> None:
    """A path nobody configured answers 404 instead of being silently accepted."""
    response = client.post(
        "/api/v1/webhooks/stripe",
        content=json.dumps({"id": "evt_1", "type": "payment.succeeded"}).encode(),
        headers={"content-type": "application/json", "x-webhook-signature": "0" * 64},
    )
    assert_error(response, 404, "NOT_FOUND")

