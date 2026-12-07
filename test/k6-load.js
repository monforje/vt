import http from 'k6/http';
import { check, sleep } from 'k6';
const base = __ENV.BASE_URL || 'http://localhost:8787';
export const options = { vus: 10, duration: '5s', thresholds: { http_req_failed: ['rate<0.01'], http_req_duration: ['p(95)<200'] } };
export default function () {
  check(http.get(base), { '200': r => r.status === 200 });
  sleep(0.1);
}
