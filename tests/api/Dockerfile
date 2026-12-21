# The API suite's own image (ADR-069).
#
# Until the cutover this was the Python application's `test` stage, which meant the suite could not
# outlive `backend/`. The suite only needs an HTTP client, a MySQL driver and a Redis client: it
# talks to the running stack over the compose network and reads the database directly for its
# side-effect assertions. Nothing from the application is installed here.

FROM python:3.12-slim-bookworm

WORKDIR /tests

COPY requirements.txt ./
RUN pip install --no-cache-dir -r requirements.txt

# The compose service mounts tests/api over this directory, so an edit runs without a rebuild.
COPY . .

CMD ["python", "-m", "pytest", "/tests", "-v"]
