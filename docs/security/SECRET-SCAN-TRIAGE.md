# فرز نتائج فحص الأسرار (gitleaks) — 2026-12-04

**الحكم:** 55 نتيجة في تاريخ مستودع التطوير (154 إيداعًا) و26 في تاريخ POLARIS1، **كلها إيجابيات كاذبة**؛ لا مفتاح حقيقيًّا، فلا إلغاء ولا تدوير.

## الأدلّة
1. كل قيمة فُحصت في سياق سطرها (القيمة لم تُنسخ إلى هذه الوثيقة): أمثلة AWS الموثّقة (`AKIAIOSFODNN7EXAMPLE`)، وتسلسلات مثل `0123456789abcdef`، وأسماء تبدأ بـ `sk-live-0123` أو `POLARIS-CANARY-`، داخل اختبارات تثبت أن الحجب يعمل.
2. مفاتيح الترجمة تطابق النمط `^p\d{2}\.[A-Za-z0-9][A-Za-z0-9_.-]*$` وتُعرض في الواجهة نصوصًا، لا تُرسل إلى أي خدمة.
3. فاحص المشروع `node tools/repo-checks/secrets.mjs --root . --history` (أشكال المزوّدين + إنتروبيا + الملفات الممنوعة + التاريخ): CLEAN.
4. بعد الإعداد (`.gitleaks.toml`، و`gitleaks:allow` على 8 أسطر اختبار، و`.gitleaksignore` لبصمات الإيداع الأول لـ POLARIS1): `gitleaks dir` على الشجرة = 0، و`gitleaks git` على تاريخ POLARIS1 = 0.

## كيف تُعالج نتيجة جديدة
لا تُضاف بصمة أو استثناء قبل فحص القيمة. سرّ حقيقي: أزله، واعتبره مكشوفًا، وألغه ودوّره عند مزوّده.

## نتائج تاريخ مستودع التطوير
| الملف | القاعدة | العدد | التصنيف |
|---|---|---|---|
| `contracts/tests/p01-sh.test.ts` | generic-api-key | 2 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `contracts/tests/p01-sh.test.ts` | jwt | 2 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `contracts/tests/p06-contracts.test.ts` | generic-api-key | 2 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `desktop/host/core/src/p03/security.rs` | generic-api-key | 2 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `desktop/host/core/src/p08/execution/sanitize.rs` | generic-api-key | 2 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `desktop/host/core/tests/p06_persistence.rs` | generic-api-key | 2 | مفتاح عدم تكرار (idempotency) في اختبار، ليس اعتمادًا |
| `desktop/host/providers/src/error.rs` | generic-api-key | 2 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `desktop/host/providers/tests/adapters.rs` | generic-api-key | 2 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `desktop/renderer/src/localization/catalog/p02-en.ts` | generic-api-key | 2 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/localization/catalog/p04-en.ts` | generic-api-key | 2 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/localization/catalog/p08-en.ts` | generic-api-key | 2 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/screens/p08/ArtifactsPanel.tsx` | generic-api-key | 2 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/screens/p08/Composer.tsx` | generic-api-key | 2 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/screens/p08/LibraryScreen.tsx` | generic-api-key | 3 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/screens/p08/SchedulesScreen.tsx` | generic-api-key | 4 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/screens/p08/SettingsPanels.tsx` | generic-api-key | 6 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `tools/p03-conformance/p03-claims.mjs` | generic-api-key | 2 | معرّف ادّعاء/قاعدة (مثل P08-BRW-PASSWORD-REFUSED) |
| `tools/p06-conformance/p06-test-groups.mjs` | generic-api-key | 2 | معرّف ادّعاء/قاعدة (مثل P08-BRW-PASSWORD-REFUSED) |
| `tools/p06-conformance/tests/p06-tools.test.mjs` | generic-api-key | 2 | قيمة مُراقِبة (canary) مصطنعة لعُدّة القياس تثبت أن السرّ لا يتسرّب |
| `tools/p08-conformance/p08-common.mjs` | generic-api-key | 2 | قيمة مُراقِبة (canary) مصطنعة لعُدّة القياس تثبت أن السرّ لا يتسرّب |
| `tools/p08-conformance/p08-derive.mjs` | generic-api-key | 2 | معرّف ادّعاء/قاعدة (مثل P08-BRW-PASSWORD-REFUSED) |
| `tools/p08-conformance/probe-missions.cmd` | generic-api-key | 2 | قيمة مُراقِبة (canary) مصطنعة لعُدّة القياس تثبت أن السرّ لا يتسرّب |
| `tools/p08-conformance/probe-remediation.cmd` | generic-api-key | 2 | قيمة مُراقِبة (canary) مصطنعة لعُدّة القياس تثبت أن السرّ لا يتسرّب |
| `tools/p08-conformance/probe-sandbox.cmd` | generic-api-key | 2 | قيمة مُراقِبة (canary) مصطنعة لعُدّة القياس تثبت أن السرّ لا يتسرّب |

## نتائج تاريخ POLARIS1 (الإيداع `c739338` وحده)
| الملف | القاعدة | العدد | التصنيف |
|---|---|---|---|
| `contracts/tests/p01-sh.test.ts` | generic-api-key | 1 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `contracts/tests/p01-sh.test.ts` | jwt | 1 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `contracts/tests/p06-contracts.test.ts` | generic-api-key | 1 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `desktop/host/core/src/p03/security.rs` | generic-api-key | 1 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `desktop/host/core/src/p08/execution/sanitize.rs` | generic-api-key | 1 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `desktop/host/core/tests/p06_persistence.rs` | generic-api-key | 1 | مفتاح عدم تكرار (idempotency) في اختبار، ليس اعتمادًا |
| `desktop/host/providers/src/error.rs` | generic-api-key | 1 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `desktop/host/providers/tests/adapters.rs` | generic-api-key | 1 | قيمة اختبار مصطنعة تثبت أن الحجب يعمل (sk-live-0123…/AKIA…EXAMPLE/xoxb-1234…) |
| `desktop/renderer/src/localization/catalog/p02-en.ts` | generic-api-key | 1 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/localization/catalog/p04-en.ts` | generic-api-key | 1 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/localization/catalog/p08-en.ts` | generic-api-key | 1 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/screens/p08/ArtifactsPanel.tsx` | generic-api-key | 1 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/screens/p08/Composer.tsx` | generic-api-key | 1 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/screens/p08/LibraryScreen.tsx` | generic-api-key | 1 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/screens/p08/SchedulesScreen.tsx` | generic-api-key | 1 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `desktop/renderer/src/screens/p08/SettingsPanels.tsx` | generic-api-key | 3 | مفتاح ترجمة `pNN.*` (معرّف نصّ واجهة) |
| `tools/p03-conformance/p03-claims.mjs` | generic-api-key | 1 | معرّف ادّعاء/قاعدة (مثل P08-BRW-PASSWORD-REFUSED) |
| `tools/p06-conformance/p06-test-groups.mjs` | generic-api-key | 1 | معرّف ادّعاء/قاعدة (مثل P08-BRW-PASSWORD-REFUSED) |
| `tools/p06-conformance/tests/p06-tools.test.mjs` | generic-api-key | 1 | قيمة مُراقِبة (canary) مصطنعة لعُدّة القياس تثبت أن السرّ لا يتسرّب |
| `tools/p08-conformance/p08-common.mjs` | generic-api-key | 1 | قيمة مُراقِبة (canary) مصطنعة لعُدّة القياس تثبت أن السرّ لا يتسرّب |
| `tools/p08-conformance/p08-derive.mjs` | generic-api-key | 1 | معرّف ادّعاء/قاعدة (مثل P08-BRW-PASSWORD-REFUSED) |
| `tools/p08-conformance/probe-missions.cmd` | generic-api-key | 1 | قيمة مُراقِبة (canary) مصطنعة لعُدّة القياس تثبت أن السرّ لا يتسرّب |
| `tools/p08-conformance/probe-remediation.cmd` | generic-api-key | 1 | قيمة مُراقِبة (canary) مصطنعة لعُدّة القياس تثبت أن السرّ لا يتسرّب |
| `tools/p08-conformance/probe-sandbox.cmd` | generic-api-key | 1 | قيمة مُراقِبة (canary) مصطنعة لعُدّة القياس تثبت أن السرّ لا يتسرّب |
