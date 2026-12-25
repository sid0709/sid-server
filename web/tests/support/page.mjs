// Just enough of a browser's page for React to draw on in Node, with the error a browser throws when a node is no
// longer where React left it; and the browsers' translators, which are what moves them.

const HTML = "http://www.w3.org/1999/xhtml";
const lost = (doing) =>
  new DOMException(`Failed to execute '${doing}' on 'Node': The node is not a child of this node.`, "NotFoundError");

class Node {
  parentNode = null;
  childNodes = [];

  constructor(nodeType, nodeName, ownerDocument) {
    Object.assign(this, { nodeType, nodeName, ownerDocument });
  }

  addEventListener() {}
  removeEventListener() {}

  get firstChild() {
    return this.childNodes[0] ?? null;
  }

  get lastChild() {
    return this.childNodes.at(-1) ?? null;
  }

  get isConnected() {
    return this.ownerDocument.contains(this);
  }

  contains(node) {
    while (node && node !== this) node = node.parentNode;
    return node === this;
  }

  appendChild(node) {
    return this.insertBefore(node, null);
  }

  insertBefore(node, before) {
    if (before && before.parentNode !== this) throw lost("insertBefore");
    node.parentNode?.removeChild(node);
    this.childNodes.splice(before ? this.childNodes.indexOf(before) : this.childNodes.length, 0, node);
    node.parentNode = this;
    return node;
  }

  removeChild(node) {
    if (node.parentNode !== this) throw lost("removeChild");
    this.childNodes.splice(this.childNodes.indexOf(node), 1);
    node.parentNode = null;
    return node;
  }

  get textContent() {
    return this.nodeValue ?? this.childNodes.map((node) => node.textContent).join("");
  }

  set textContent(words) {
    for (const node of [...this.childNodes]) this.removeChild(node);
    if (words) this.appendChild(this.ownerDocument.createTextNode(words));
  }
}

class Element extends Node {
  #attributes = new Map();
  clientWidth = 1000;
  clientHeight = 600;
  style = {
    setProperty(name, value) {
      this[name] = value;
    },
  };

  constructor(localName, namespaceURI, ownerDocument) {
    super(1, namespaceURI === HTML ? localName.toUpperCase() : localName, ownerDocument);
    Object.assign(this, { localName, namespaceURI, tagName: this.nodeName });
  }

  setAttribute(name, value) {
    this.#attributes.set(name, String(value));
  }

  removeAttribute(name) {
    this.#attributes.delete(name);
  }

  getAttribute(name) {
    return this.#attributes.get(name) ?? null;
  }

  /** Knows the selectors the site's code uses here: `tag`, `.class` and `[name="value"]`. */
  matches(selector) {
    const [, name, value] = /^\[([\w-]+)="(.*)"\]$/.exec(selector) ?? [];
    if (name) return this.getAttribute(name) === value;
    if (selector[0] !== ".") return this.localName === selector;
    return (this.getAttribute("class") ?? "").split(" ").includes(selector.slice(1));
  }

  querySelectorAll(selector) {
    const inside = this.childNodes.filter((node) => node.nodeType === 1);
    return inside.flatMap((node) => [...(node.matches(selector) ? [node] : []), ...node.querySelectorAll(selector)]);
  }

  querySelector(selector) {
    return this.querySelectorAll(selector)[0] ?? null;
  }

  /** A `<select>`'s. */
  get options() {
    return this.querySelectorAll("option");
  }

  getBoundingClientRect() {
    return { left: 0, top: 0, width: 100, height: 20 };
  }

  scrollTo() {}
  scrollIntoView() {}
}

class Document extends Node {
  hidden = false;

  constructor() {
    super(9, "#document", null);
    this.documentElement = this.appendChild(this.createElement("html"));
    this.body = this.documentElement.appendChild(this.createElement("body"));
    this.activeElement = this.body;
    this.defaultView = globalThis;
  }

  createElement(name) {
    return new Element(name, HTML, this);
  }

  createElementNS(namespace, name) {
    return new Element(name, namespace, this);
  }

  createTextNode(words) {
    return Object.assign(new Node(3, "#text", this), { nodeValue: String(words) });
  }
}

export const document = new Document();

Object.assign(globalThis, {
  window: globalThis,
  document,
  Node,
  HTMLIFrameElement: class {},
  matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }),
  ResizeObserver: class {
    observe() {}
    disconnect() {}
  },
  /** Everything is on the screen. */
  IntersectionObserver: class {
    constructor(seen) {
      this.seen = seen;
    }
    observe() {
      this.seen([{ isIntersecting: true, intersectionRatio: 1 }]);
    }
    disconnect() {}
  },
  IS_REACT_ACT_ENVIRONMENT: true,
});

/** Presses a button: React keeps an element's handlers beside it. */
export const press = (button) => button[Object.keys(button).find((key) => key.startsWith("__reactProps$"))].onClick();

/** The text translators wrote: they leave it alone when they come by again. */
const written = new WeakSet();

/** Puts new text in place of `text`, which React still holds. The words stay as they are, to be compared. */
function rewrite(text) {
  const next = document.createTextNode(text.nodeValue);
  written.add(next);
  text.parentNode.insertBefore(next, text);
  text.parentNode.removeChild(text);
  return next;
}

/** Google's translator: new text inside `<font><font>` for each run of words. It heeds `translate="no"`. */
export function google(node) {
  if (node.getAttribute("translate") === "no") return;
  for (const child of [...node.childNodes]) {
    if (child.nodeType === 1) google(child);
    else if (child.nodeValue.trim() && !written.has(child)) {
      const font = node.insertBefore(document.createElement("font"), child);
      font.appendChild(document.createElement("font")).appendChild(child);
      rewrite(child);
    }
  }
}

const SMALL = ["a", "b", "br", "code", "em", "i", "img", "small", "span", "strong", "sup", "svg"];

/**
 * Edge's translator, as pages saved after it show: new text for each run of words, and a line that mixes words with
 * small elements moves into one `<font>`, elements and all. Whether it heeds `translate="no"` is not documented, so
 * here it does not.
 */
export function edge(node) {
  let line = [];
  const move = () => {
    if (line.length > 1 && line.some((one) => one.textContent.trim())) {
      const font = node.insertBefore(document.createElement("font"), line[0]);
      line.forEach((one) => font.appendChild(one));
    }
    line = [];
  };
  if (node.localName !== "font") {
    for (const child of [...node.childNodes]) {
      if (child.nodeType === 3 || SMALL.includes(child.localName)) line.push(child);
      else move();
    }
    move();
  }
  for (const child of [...node.childNodes]) {
    if (child.nodeType === 1) edge(child);
    else if (child.nodeValue.trim() && !written.has(child)) rewrite(child);
  }
}
