// Playwright reporter: each test is a case of the indicator named by its tag (`@integrity`, `@interaction`, …);
// `measure` annotations carry values with their own bars. Writes report.md and ledger.jsonl per run.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { BARS, judge, standingOfValue, wilson } from './indicator.mjs';

const pct = (x) => `${(x * 100).toFixed(1)} %`;

export default class AcceptanceReporter {
  constructor({ dir = process.env.ACCEPTANCE_REPORT_DIR ?? '.ergon/reports/acceptance' } = {}) {
    this.dir = dir;
    this.rows = [];
  }

  onTestEnd(test, result) {
    const indicator = test.tags.map((t) => t.slice(1)).find((t) => t in BARS);
    const measures = result.annotations.filter((a) => a.type === 'measure').map((a) => JSON.parse(a.description));
    const notes = result.annotations.filter((a) => a.type !== 'measure' && a.description).map((a) => `${a.type}: ${a.description}`);
    this.rows.push({ case: test.titlePath().slice(2).join(' › '), indicator, status: result.status, ms: result.duration, measures, notes });
  }

  onEnd() {
    const stamp = new Date().toISOString().replace(/[:.]/g, '-');
    const out = join(this.dir, stamp);
    mkdirSync(out, { recursive: true });
    const judged = this.rows.filter((r) => r.indicator && r.status !== 'skipped');
    const lines = Object.entries(BARS).map(([name, bar]) => {
      const cases = judged.filter((r) => r.indicator === name);
      const failures = cases.filter((r) => r.status !== 'passed').length;
      const [lo, hi] = wilson(failures, cases.length);
      return `| ${name} | ${bar.title} | ${cases.length} | ${failures} | ${pct(lo)}–${pct(hi)} | ${judge(bar, { failures, trials: cases.length })} |`;
    });
    const measures = judged.flatMap((r) => r.measures.map((m) => `| ${r.case} | ${m.name} | ${m.value} ${m.unit ?? ''} | ${m.bar.direction} ${m.bar.threshold ?? ''} | ${standingOfValue(m.bar, m.value)} |`));
    const failed = judged.filter((r) => r.status !== 'passed').map((r) => `- ${r.indicator} · ${r.case}: ${r.status}`);
    const md = [
      `# Acceptance — ${stamp}`,
      '',
      '| Indicator | Bar | Cases | Failures | Wilson 95 % | Standing |',
      '|---|---|---|---|---|---|',
      ...lines,
      '',
      '## Measures',
      '',
      '| Case | Measure | Value | Bar | Standing |',
      '|---|---|---|---|---|',
      ...measures,
      '',
      '## Notes',
      '',
      ...([...new Set(judged.flatMap((r) => r.notes))].map((n) => `- ${n}`).concat(judged.some((r) => r.notes.length) ? [] : ['none'])),
      '',
      '## Failures',
      '',
      ...(failed.length ? failed : ['none']),
      '',
    ].join('\n');
    writeFileSync(join(out, 'report.md'), md);
    writeFileSync(join(out, 'ledger.jsonl'), `${this.rows.map((r) => JSON.stringify(r)).join('\n')}\n`);
    process.stdout.write(`acceptance report: ${join(out, 'report.md')}\n`);
  }
}
