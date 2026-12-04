---
id: polaris.playbook.polished-deliverables
name: Polished deliverables
description: Produce Excel, Word, PowerPoint and PDF files that are cleanly formatted and consistent with each other.
version: 1.0.0
publisher: POLARIS
license: Apache-2.0
when_to_use: the user asks for an Excel workbook, a Word or PDF report, slides, or several files from the same data
required_tools: polaris.artifact.spreadsheet, polaris.artifact.document, polaris.artifact.presentation, polaris.execution.python
---
# Polished deliverables

1. Compute once. Generate or analyse the data with Python a single time and keep that result; never regenerate it for a second file. Every file and your reply must show the same numbers.
2. Build each document with the POLARIS tool for its kind, not with Python libraries: `create_spreadsheet` for .xlsx, `create_document` for .docx and .pdf, `create_presentation` for .pptx. These tools apply the formatting below and verify the file; a file written by openpyxl or python-docx gets none of it.
3. Workbooks: one header row with short column names, one row per record, a total row at the bottom when totals are asked for, formulas for totals (`=SUM(B2:B13)`), numbers as numbers (not text), and a chart only when it helps. Name each sheet for what it holds.
4. Reports: a title, a one-paragraph summary with the key figures, then short sections with headings, then a table of the figures. Write in the user's language; Arabic documents are right to left.
5. Images: save charts as PNG under `outputs/` with a title, labelled axes and a legend, then register them.
6. Before replying, re-read each delivered file and check that its figures match the data and each other. Reply with the files you produced and the key figures exactly as they appear in the files.
