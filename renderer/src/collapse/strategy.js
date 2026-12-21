// The strategy a view asks the core for, and the view each choice of the panel's selector builds from the one the host gave.
// Only the view changes: the graph is the same and the core re-projects it, so the cut and the camera stay.

const labelsOf = (graph) => [...new Set(graph.edges.map((e) => e.label))].sort();

/** The relations a strategy that walks edges uses: the view's own when it names some, else every label of the graph. */
const relationsOf = (view, graph) => view.strategy.relations ?? labelsOf(graph);

/** One builder per strategy of the core (docs/spec/04-CORE.md §4): (original view, graph) -> the `strategy` object. */
const BUILDERS = Object.freeze({
  // Going back to the original dependency-layers keeps its tuning (`tiebreak`, `emitCycleSignals`); anything else starts bare.
  'dependency-layers': (view, graph) => (view.strategy.type === 'dependency-layers' ? view.strategy : { type: 'dependency-layers', relations: relationsOf(view, graph) }),
  containment: () => ({ type: 'containment' }),
  flow: (view, graph) => ({ type: 'flow', relations: relationsOf(view, graph) }),
  communities: (view, graph) => ({ type: 'communities', relations: relationsOf(view, graph) }),
});

export const STRATEGIES = Object.freeze(Object.keys(BUILDERS));

/** The view that asks for strategy `type`, built from the host's original `view` and the `graph`; unknown names throw. */
export const nextView = (view, graph, type) => {
  if (!Object.hasOwn(BUILDERS, type)) throw new Error(`unknown strategy: ${type}`);
  return { ...view, strategy: BUILDERS[type](view, graph) };
};
