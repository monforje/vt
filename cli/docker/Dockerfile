# Playwright + Lighthouse + k6 + chrome-devtools-mcp в одном образе.
# CLI собирает и запускает этот образ как linux/amd64 (в том числе на ARM64).
# chrome-headless-shell вшит в образ (ревизия, которую поддерживает эта версия Playwright): ставить Chrome на хост не нужно.
FROM node:24-slim

ARG PLAYWRIGHT_VERSION=1.65.0
ARG LIGHTHOUSE_VERSION=13.6.0
ARG DEVTOOLS_MCP_VERSION=1.12.0
ARG K6_VERSION=2.3.0
ARG AXE_VERSION=4.10.3

# библиотеки для chrome-headless-shell + утилиты + шрифты (CJK: WenQuanYi Zen Hei — китайский, кана, хангыль; эмодзи), один слой
RUN apt-get update -qq \
 && apt-get install -y -qq --no-install-recommends \
      ca-certificates curl \
      libnss3 libnspr4 libatk1.0-0 libatk-bridge2.0-0 libcups2 libdrm2 \
      libxkbcommon0 libxcomposite1 libxdamage1 libxfixes3 libxrandr2 libgbm1 \
      libasound2 libpango-1.0-0 libcairo2 libdbus-1-3 fonts-liberation fonts-dejavu-core \
      fonts-wqy-zenhei fonts-noto-color-emoji \
 && rm -rf /var/lib/apt/lists/*

# npm-пакеты + обрезка (sentry у Lighthouse, corepack, map/md/d.ts)
RUN PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 npm i -g --no-fund --no-audit \
      playwright@${PLAYWRIGHT_VERSION} @playwright/test@${PLAYWRIGHT_VERSION} \
      lighthouse@${LIGHTHOUSE_VERSION} \
      chrome-devtools-mcp@${DEVTOOLS_MCP_VERSION} \
      axe-core@${AXE_VERSION} \
 && cd /usr/local/lib/node_modules \
 && rm -rf corepack lighthouse/node_modules/@sentry lighthouse/node_modules/sentry \
 && find . -type f \( -name '*.map' -o -name '*.md' -o -name '*.d.ts' -o -name '*.d.mts' \) -delete \
 && npm cache clean --force && rm -rf /tmp/* /root/.npm

# chrome-headless-shell и ffmpeg из штатного реестра Playwright; /opt/chrome — стабильный путь для Lighthouse, k6 и MCP.
ENV PLAYWRIGHT_BROWSERS_PATH=/opt/pw-browsers
RUN playwright install chromium-headless-shell ffmpeg \
 && bin="$(find /opt/pw-browsers -type f -name chrome-headless-shell | head -n1)" && test -x "$bin" \
 && ln -s "$(dirname "$bin")" /opt/chrome \
 && /opt/chrome/chrome-headless-shell --version | tee /opt/chrome/VERSION \
 && chmod -R a+rX /opt/pw-browsers && rm -rf /tmp/*

RUN curl -fsSL "https://github.com/grafana/k6/releases/download/v${K6_VERSION}/k6-v${K6_VERSION}-linux-amd64.tar.gz" \
  | tar xz --strip-components=1 -C /usr/local/bin "k6-v${K6_VERSION}-linux-amd64/k6"

COPY lib/ /usr/local/lib/vt/

ENV HOME=/tmp \
    NODE_PATH=/usr/local/lib/node_modules \
    CHROME_PATH=/opt/chrome/chrome-headless-shell \
    K6_BROWSER_EXECUTABLE_PATH=/opt/chrome/chrome-headless-shell \
    K6_BROWSER_HEADLESS=true \
    K6_BROWSER_ARGS=no-sandbox
WORKDIR /work
