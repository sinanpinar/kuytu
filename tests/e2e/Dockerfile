# Browser test runner. The official Playwright image already contains Chromium and the
# operating-system libraries, so only the test package is installed here.
FROM mcr.microsoft.com/playwright:v1.64.1-noble

WORKDIR /tests

COPY package.json ./
RUN npm install --no-audit --no-fund

COPY . .

ENV CI=1 \
    PLAYWRIGHT_BROWSERS_PATH=/ms-playwright

CMD ["npx", "playwright", "test"]
