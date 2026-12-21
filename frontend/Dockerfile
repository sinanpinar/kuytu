# syntax=docker/dockerfile:1
# =============================================================================
# Kuytu — Next.js web app (standalone output)
# =============================================================================
# Build:  docker compose build web   (or `make prod-up`, which builds both images)
# The image contains only the standalone server, `.next/static` and `public`; secrets and
# environment values come from the compose service at runtime (never baked in).
# =============================================================================

FROM node:22-alpine AS deps
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci

FROM node:22-alpine AS builder
WORKDIR /app
ENV NEXT_TELEMETRY_DISABLED=1
# The build validates the server environment *and* prerenders data (categories, plans, sitemap),
# so it needs a reachable API. Compose builds this stage with host networking and passes the
# published dev API address; a CI build starts the API first and overrides the arg.
ARG API_BASE_URL
ARG NEXT_PUBLIC_SITE_URL
ARG COOKIE_SECURE
ARG TRUST_UPSTREAM_PROXY
ENV API_BASE_URL=$API_BASE_URL \
    NEXT_PUBLIC_SITE_URL=$NEXT_PUBLIC_SITE_URL \
    COOKIE_SECURE=$COOKIE_SECURE \
    TRUST_UPSTREAM_PROXY=$TRUST_UPSTREAM_PROXY
COPY --from=deps /app/node_modules ./node_modules
COPY . .
RUN npm run build

FROM node:22-alpine AS runner
WORKDIR /app
ENV NODE_ENV=production \
    NEXT_TELEMETRY_DISABLED=1
RUN addgroup --system --gid 1001 nodejs && adduser --system --uid 1001 nextjs

COPY --from=builder /app/public ./public
COPY --from=builder --chown=nextjs:nodejs /app/.next/standalone ./
COPY --from=builder --chown=nextjs:nodejs /app/.next/static ./.next/static

USER nextjs
ARG WEB_PORT
EXPOSE ${WEB_PORT}
CMD ["node", "server.js"]