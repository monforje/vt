# Playwright + Lighthouse + k6 + chrome-devtools-mcp в одном образе.
# CLI собирает и запускает этот образ как linux/amd64 (в том числе на ARM64).
# Chrome в образ НЕ вшит: chrome-headless-shell монтируется с хоста в /opt/chrome.
FROM node:24-slim

ARG PLAYWRIGHT_VERSION=1.65.0
ARG LIGHTHOUSE_VERSION=13.6.0
ARG DEVTOOLS_MCP_VERSION=1.12.0
ARG K6_VERSION=2.3.0
ARG AXE_VERSION=4.10.3

# библиотеки для chrome-headless-shell + утилиты + шрифты (CJK: WenQuanYi Zen Hei — китайский, кана, хангыль; эмодзи), один слой
RUN apt-get update -qq \
 && apt-get install -y -qq --no-install-recommends \
      ca-certificates curl jq unzip \
      libnss3 libnspr4 libatk1.0-0 libatk-bridge2.0-0 libcups2 libdrm2 \
      libxkbcommon0 libxcomposite1 libxdamage1 libxfixes3 libxrandr2 libgbm1 \
      libasound2 libpango-1.0-0 libcairo2 libdbus-1-3 fonts-liberation fonts-dejavu-core \
      fonts-wqy-zenhei fonts-noto-color-emoji \
 && rm -rf /var/lib/apt/lists/*

# npm-пакеты + обрезка (sentry у Lighthouse, corepack, map/md/d.ts)
ENV PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1
RUN npm i -g --no-fund --no-audit \
      playwright@${PLAYWRIGHT_VERSION} @playwright/test@${PLAYWRIGHT_VERSION} \
      lighthouse@${LIGHTHOUSE_VERSION} \
      chrome-devtools-mcp@${DEVTOOLS_MCP_VERSION} \
      axe-core@${AXE_VERSION} \
 && cd /usr/local/lib/node_modules \
 && rm -rf corepack lighthouse/node_modules/@sentry lighthouse/node_modules/sentry \
 && find . -type f \( -name '*.map' -o -name '*.md' -o -name '*.d.ts' -o -name '*.d.mts' \) -delete \
 && npm cache clean --force && rm -rf /tmp/* /root/.npm

# «Фальшивый» реестр браузеров Playwright: симлинк на смонтированный chrome-headless-shell.
# Благодаря ему работают `playwright test|screenshot|pdf` без executablePath.
ENV PLAYWRIGHT_BROWSERS_PATH=/opt/pw-browsers
RUN node -e " \
  const b=require('/usr/local/lib/node_modules/playwright/node_modules/playwright-core/browsers.json').browsers.find(x=>x.name==='chromium-headless-shell'); \
  const fs=require('fs'); const d='/opt/pw-browsers/chromium_headless_shell-'+b.revision; \
  fs.mkdirSync(d+'/chrome-headless-shell-linux64',{recursive:true}); \
  fs.symlinkSync('/opt/chrome/chrome-headless-shell', d+'/chrome-headless-shell-linux64/chrome-headless-shell'); \
  fs.writeFileSync(d+'/INSTALLATION_COMPLETE',''); \
  fs.chmodSync('/opt/pw-browsers',0o755);" \
 && playwright install ffmpeg && chmod -R a+rX /opt/pw-browsers

RUN curl -fsSL "https://github.com/grafana/k6/releases/download/v${K6_VERSION}/k6-v${K6_VERSION}-linux-amd64.tar.gz" \
  | tar xz --strip-components=1 -C /usr/local/bin "k6-v${K6_VERSION}-linux-amd64/k6"

COPY lib/ /usr/local/lib/vt/

# В локали C Chromium пропускает при upload пути с нелатинскими символами.
ENV LANG=C.UTF-8 \
    HOME=/tmp \
    NODE_PATH=/usr/local/lib/node_modules \
    CHROME_PATH=/opt/chrome/chrome-headless-shell \
    K6_BROWSER_EXECUTABLE_PATH=/opt/chrome/chrome-headless-shell \
    K6_BROWSER_HEADLESS=true \
    K6_BROWSER_ARGS=no-sandbox
WORKDIR /work
