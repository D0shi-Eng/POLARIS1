# تحذيرات التبعيات (cargo audit) — 2026-12-16

**الحكم:** 0 ثغرات معروفة. 8 تحذيرات باقية من نوع «غير مُصان» أو «unsound». لا يصل أيٌّ منها إلى مسار تنفيذ في POLARIS على Windows،
ولا يُزال إلا بتحديث من المصدر (Tauri). بوابة CI (`cargo audit`) تفشل على أي ثغرة، والتحذيرات تُعرض ولا توقفها.

## ما أُصلح في مراجعة 2026-12-16
ثلاث ثغرات في serde_json نُشرت بعد آخر CI أخضر، وواحدة في semver (npm، أداة بناء). أهمّها لـ POLARIS RUSTSEC-2026-0650: المضيف
يحلّل JSON من النموذج والأدوات والموصلات، وهو مدخل غير موثوق.

| التبعية | قبل | بعد | المرجع |
|---|---|---|---|
| serde_json | 1.0.151 | 1.0.157 | RUSTSEC-2026-0650 (فيض المكدّس عند تحليل مدخل غير موثوق)، RUSTSEC-2026-0649، RUSTSEC-2026-0659 |
| serde، serde_core، serde_derive | 1.0.229 (مسحوبة) | 1.0.230 | yanked |
| semver (npm، عبر @babel/core في أداة البناء) | 6.3.1 | 6.3.2 | GHSA-rfgr-cjwv-66j6 (ReDoS) |

## ما أُصلح في مراجعة 2026-12-04
| التبعية | قبل | بعد | المرجع |
|---|---|---|---|
| curve25519-dalek (عبر ed25519-dalek 2→3) | 4.1.3 | 5.1.0 | RUSTSEC-2026-0620 (ثغرة) |
| url | 2.5.8 | 2.5.9 | RUSTSEC-2026-0592 (ثغرة) |
| cookie | 0.18.2 | 0.18.3 | RUSTSEC-2026-0594 (ثغرة) |
| tokio | 1.53.1 | 1.54.1 | RUSTSEC-2026-0386 (unsound، `AsyncFd` على Unix) |
| rustix | 1.1.4 | 1.1.6 | RUSTSEC-2026-0486 (unsound، xattr على Unix) |
| pin-project-lite | 0.2.17 (مسحوب) | 0.2.19 | yanked |
| ws (npm، أداة اختبار) | 8.21.3 | 8.23.1 | GHSA-37g9-w4hg-h9qr |

## الباقي، وأثره الفعلي
| التبعية | النوع | من أين | يُبنى على Windows؟ | الأثر على POLARIS |
|---|---|---|---|---|
| glib 0.18.5 | unsound (RUSTSEC-2024-0429) | gtk عبر Tauri/wry لـ Linux | لا (`cargo tree --target x86_64-pc-windows-msvc` فارغ) | لا شيء على Windows. على Linux لا يُستعمل `VariantStrIter` في شيفرتنا. |
| chrono 0.4.45 | غير مُصان (RUSTSEC-2026-0543) | سلسلة GTK لـ Linux | لا | لا شيء على Windows. |
| proc-macro-error 1.0.4 | غير مُصان (RUSTSEC-2024-0370) | ماكرو بناء في سلسلة GTK | لا | ماكرو وقت الترجمة فقط. |
| unic-char-property، unic-char-range، unic-common، unic-ucd-ident، unic-ucd-version 0.9.0 | غير مُصانة (RUSTSEC-2025-0075/0080/0081/0098/0100) | urlpattern 0.3 ← tauri-utils 2.x | نعم | جداول Unicode ثابتة لمطابقة أنماط عناوين Tauri الداخلية. لا ثغرة معروفة ولا مدخل من المستخدم يصلها. الإزالة تحتاج tauri-utils 3 (alpha الآن)، ولا تُرقّى إلى alpha في منتج. |

## متى يُعاد النظر
عند إصدار Tauri 3 مستقرًّا، أو حين يصير أيّ تحذير ثغرةً. يُفحص في CI عند كل دفع.
