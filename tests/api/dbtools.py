"""Direct MySQL and Redis handles for the suite, built from the environment.

Deliberately independent of the application package: the same suite has to run against the Rust
implementation during the migration (ADR-060), where ``import app`` does not exist. Everything
here comes from the same environment variables the application reads, so the handles point at
the database and Redis the stack is really using.
"""

from __future__ import annotations

import os
from functools import lru_cache
from urllib.parse import quote_plus

import redis
from sqlalchemy import Engine, create_engine
from sqlalchemy.orm import Session, sessionmaker


def mysql_url() -> str:
    """The SQLAlchemy URL for the stack's MySQL database.

    Credentials are percent-encoded: a database password is free-form and may contain ``@``,
    ``/`` or ``:``, each of which would otherwise change how the URL is parsed.
    """
    user = quote_plus(os.environ["DB_USER"])
    password = quote_plus(os.environ["DB_PASSWORD"])
    host = os.environ["DB_HOST"]
    port = os.environ.get("DB_PORT", "3306")
    name = os.environ["DB_NAME"]
    return f"mysql+pymysql://{user}:{password}@{host}:{port}/{name}?charset=utf8mb4"


@lru_cache(maxsize=1)
def get_engine() -> Engine:
    """One engine per test process; `pool_pre_ping` survives a dropped connection."""
    return create_engine(mysql_url(), pool_pre_ping=True, future=True)


@lru_cache(maxsize=1)
def _session_factory() -> sessionmaker[Session]:
    return sessionmaker(bind=get_engine(), expire_on_commit=False)


def create_session() -> Session:
    """A new session for a persistence check or for cleanup."""
    return _session_factory()()


def redis_client() -> redis.Redis:
    """A synchronous Redis handle configured exactly like the application's."""
    return redis.Redis(
        host=os.environ["REDIS_HOST"],
        port=int(os.environ.get("REDIS_PORT", "6379")),
        password=os.environ.get("REDIS_PASSWORD") or None,
        db=int(os.environ.get("REDIS_DB", "0")),
        decode_responses=True,
    )
