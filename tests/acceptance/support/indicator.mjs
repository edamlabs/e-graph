// Indicators and their bars, after findr-lib's acceptance engine (Bar, Wilson judgement, standings), domain-free.
// A case passes or fails; an indicator is the failure rate of its cases judged against a bar, or a measured value.

const Z = 1.959963984540054;

/** Bars per indicator: `upper` bounds a failure rate (or a value from above), `lower` a value from below. */
export const BARS = Object.freeze({
  integrity: Object.freeze({ direction: 'upper', threshold: 0, least: 1, title: 'Loads and draws without error, drawing equal to the projection' }),
  fidelity: Object.freeze({ direction: 'upper', threshold: 0, least: 1, title: 'What is shown says what the projection says' }),
  interaction: Object.freeze({ direction: 'upper', threshold: 0, least: 1, title: 'Search, filter, select, zoom, turn, fold do what they claim' }),
  performance: Object.freeze({ direction: 'upper', threshold: 0, least: 1, title: 'Measured values within their own bars' }),
});

/** Wilson 95 % interval of a failure rate; `[0, 1]` with no trials. */
export const wilson = (failures, trials) => {
  if (trials === 0) return [0, 1];
  const p = failures / trials;
  const d = 1 + (Z * Z) / trials;
  const centre = (p + (Z * Z) / (2 * trials)) / d;
  const half = (Z * Math.sqrt((p * (1 - p)) / trials + (Z * Z) / (4 * trials * trials))) / d;
  return [Math.max(0, centre - half), Math.min(1, centre + half)];
};

/** MET, MISSED or INCONCLUSIVE for a failure count against a rate bar; a zero bar is exact. */
export const judge = (bar, { failures, trials }) => {
  if (bar.direction === 'reported') return 'REPORTED';
  if (bar.threshold === 0) return failures > 0 ? 'MISSED' : trials >= bar.least ? 'MET' : 'INCONCLUSIVE';
  const [lo, hi] = wilson(failures, trials);
  if (lo > bar.threshold) return 'MISSED';
  return hi <= bar.threshold && trials >= bar.least ? 'MET' : 'INCONCLUSIVE';
};

/** A single measured value against its bar: `lower` wants at least the threshold, `upper` at most. */
export const standingOfValue = (bar, value) =>
  bar.direction === 'reported' ? 'REPORTED' : (bar.direction === 'lower' ? value >= bar.threshold : value <= bar.threshold) ? 'MET' : 'MISSED';
