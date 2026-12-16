// Label budget: which HTML labels are shown this frame.

/** Tiers, lower first: the selection, the trunk, search matches, everything else. */
export const TIER = Object.freeze({ selected: 0, trunk: 1, match: 2, rest: 3 });

const overlap = (a, b) => !(a[2] < b[0] || a[0] > b[2] || a[3] < b[1] || a[1] > b[3]);

/**
 * Indices (`item.i`) of the labels to show. `items` are `{ i, box: [x0, y0, x1, y1], depth, tier, hidden? }`; `hidden`
 * marks one off-screen or behind the camera. Candidates go by tier, then nearest to the camera (smaller `depth`); one that
 * overlaps an accepted label is dropped, and at most `max` are kept. The selection is always shown, overlap or not.
 */
export const chooseLabels = (items, max) => {
  const taken = [];
  const shown = new Set();
  items
    .filter((it) => !it.hidden)
    .sort((a, b) => a.tier - b.tier || a.depth - b.depth)
    .forEach((it) => {
      const forced = it.tier === TIER.selected;
      if (!forced && (shown.size >= max || taken.some((box) => overlap(it.box, box)))) return;
      shown.add(it.i);
      taken.push(it.box);
    });
  return shown;
};
