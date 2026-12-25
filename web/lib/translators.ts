// A browser's translator rearranges the page behind React's back. Google's puts new text in place of the text React
// drew; Edge's moves a whole line, with the small elements in it, into a <font>. When React then takes such a node
// away, or puts something before it, the browser finds no such child there and throws, and React gives up the page:
// the visitor is left with an error screen. Here the node is taken from where it is now, or built before it there.
//
// What the page then says is up to the components: text that changes stands alone in its element, because React writes
// such text over whatever the element holds. Beside a sibling it would write to the text that is gone.

/** Where `node`, which React put in `parent`, is now: there still or deeper inside, or nowhere (null). */
function whereabouts(parent: Node, node: Node): Node | null {
  // In some other part of the page it is no translator's doing: the browser says so, as it always did.
  return node.parentNode && !parent.contains(node) ? parent : node.parentNode;
}

export function bearTranslators() {
  const { insertBefore, removeChild } = Node.prototype;

  Node.prototype.removeChild = function <T extends Node>(child: T): T {
    const parent = whereabouts(this, child);
    return parent ? (removeChild.call(parent, child) as T) : child;
  };

  Node.prototype.insertBefore = function <T extends Node>(node: T, before: Node | null): T {
    const parent = before && whereabouts(this, before);
    return insertBefore.call(parent ?? this, node, parent && before) as T;
  };
}
