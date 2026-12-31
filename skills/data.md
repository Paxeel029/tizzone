# data
when: csv, excel, json, sql, sqlite, database, chart, statistics, table, data, grafico, statistiche, tabella, dati

- Look at the data first: first rows, row count, types, blanks, duplicates, separator, encoding, decimal comma or point.
- Never change the original file: write a new one.
- Check the sums with a total computed in a second way. Say how many rows you discarded and why.
- SQL: `?` parameters, never concatenated strings. A transaction for updates; a trial `SELECT` before `UPDATE` or `DELETE`.
- Charts: the type follows the question (trend: lines; comparison: horizontal bars). Axes with units, a title that states the result. Without libraries, SVG works.
