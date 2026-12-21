#!/usr/bin/env python3
"""Regenerate the Rust compatibility fixtures from the Python libraries.

The Rust rewrite must read what the Python application already wrote: bcrypt password hashes,
AES-256-GCM encrypted integration secrets, HS256 access tokens and HMAC verification-code
digests. This script produces those values with the *Python* implementations, so the Rust side
proves compatibility against the source of truth rather than against itself.

Run it somewhere the Python libraries are installed (bcrypt, PyJWT, cryptography). The Python
application was removed at the cutover (ADR-069) and the pre-cutover git history no longer exists
(ADR-078), so the libraries have to come from the pinned versions in the archived
`backend/migrations/_alembic_history/` era or from any environment you control:

    python3 -m venv /tmp/vec
    /tmp/vec/bin/pip install -q bcrypt PyJWT cryptography
    /tmp/vec/bin/python backend/scripts/generate-compat-vectors.py

The fixtures are frozen history: they only change when a stored format changes, and that is a
deliberate, reviewed act — never a routine step. Nothing in the running product needs this script;
it exists so a future format change can be proven against the writer that produced the old bytes.

The output is the contents of
``backend/crates/kuytu-core/tests/fixtures/compat_vectors.json``. Every value is a
throwaway fixture: the secrets below are test-only and must never be used by a deployment.
"""

from __future__ import annotations

import base64
import hashlib
import hmac
import json
from datetime import UTC, datetime, timedelta

import bcrypt
import jwt
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

# Test-only, deliberately obvious values.
JWT_SECRET = "test-jwt-secret-do-not-use-in-production"
ENCRYPTION_KEY = bytes(range(32))
NONCE = bytes(range(12))
PLAINTEXT = "integration-secret-value"
PASSWORD = "Correct-Horse-9!"
HMAC_BINDING = "42"
HMAC_CODE = "123456"


def main() -> None:
    ciphertext = AESGCM(ENCRYPTION_KEY).encrypt(NONCE, PLAINTEXT.encode(), None)
    now = datetime.now(UTC)
    token = jwt.encode(
        {
            "sub": "42",
            "role": "admin",
            "iat": now,
            "exp": now + timedelta(days=7300),
        },
        JWT_SECRET,
        algorithm="HS256",
    )

    vectors = {
        "_comment": (
            "Test-only vectors produced by the Python application's own libraries "
            "(bcrypt, cryptography AESGCM, PyJWT). Every secret here is a throwaway fixture, "
            "never a real credential. Regenerate with "
            "backend/scripts/generate-compat-vectors.py inside the api container."
        ),
        "jwt_secret": JWT_SECRET,
        "encryption_key_b64": base64.urlsafe_b64encode(ENCRYPTION_KEY).decode(),
        "aes_plaintext": PLAINTEXT,
        "aes_payload": base64.urlsafe_b64encode(NONCE + ciphertext).decode(),
        "bcrypt_password": PASSWORD,
        "bcrypt_hash": bcrypt.hashpw(PASSWORD.encode(), bcrypt.gensalt(rounds=10)).decode(),
        "jwt": token,
        "jwt_expected_sub": "42",
        "jwt_expected_role": "admin",
        "hmac_binding": HMAC_BINDING,
        "hmac_code": HMAC_CODE,
        "hmac_digest": hmac.new(
            JWT_SECRET.encode(), f"{HMAC_BINDING}:{HMAC_CODE}".encode(), hashlib.sha256
        ).hexdigest(),
    }
    print(json.dumps(vectors, indent=2))


if __name__ == "__main__":
    main()
