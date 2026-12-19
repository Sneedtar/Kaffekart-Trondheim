FROM node:22-bookworm-slim AS deps
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci

FROM node:22-bookworm-slim AS build
WORKDIR /app
COPY --from=deps /app/node_modules ./node_modules
COPY . .
# BACKEND_URL brukes av Next.js-rewrites og bakes inn ved bygging
ARG BACKEND_URL=http://backend:8080
ARG NEXT_PUBLIC_TILE_URL=https://tile.openstreetmap.org/{z}/{x}/{y}.png
ENV BACKEND_URL=$BACKEND_URL NEXT_PUBLIC_TILE_URL=$NEXT_PUBLIC_TILE_URL NEXT_TELEMETRY_DISABLED=1
RUN npm run build

FROM node:22-bookworm-slim
WORKDIR /app
ENV NODE_ENV=production NEXT_TELEMETRY_DISABLED=1 PORT=3000 HOSTNAME=0.0.0.0
RUN useradd --system --uid 10001 next
COPY --from=build --chown=next /app/.next/standalone ./
COPY --from=build --chown=next /app/.next/static ./.next/static
COPY --from=build --chown=next /app/public ./public
USER next
EXPOSE 3000
CMD ["node", "server.js"]
