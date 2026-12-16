// UI 공통 DOM·SVG·포맷 헬퍼.

export const moneyFormatter = new Intl.NumberFormat("ko-KR");

export function requireElement<T extends Element>(id: string): T {
  const node = document.querySelector<T>(`#${id}`);
  if (!node) {
    throw new Error(`#${id} 요소를 찾을 수 없다`);
  }
  return node;
}

export function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = className;
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
}

const SVG_NS = "http://www.w3.org/2000/svg";

export function svg<K extends keyof SVGElementTagNameMap>(
  tag: K,
  attributes: Record<string, string | number>,
  text?: string,
): SVGElementTagNameMap[K] {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [name, value] of Object.entries(attributes)) {
    node.setAttribute(name, String(value));
  }
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
}

export function objectParticle(name: string): string {
  if (name.length === 0) {
    return "을(를)";
  }
  const code = name.charCodeAt(name.length - 1);
  if (code < 0xac00 || code > 0xd7a3) {
    return "을(를)";
  }
  return (code - 0xac00) % 28 === 0 ? "를" : "을";
}

export function describeError(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return "알 수 없는 오류가 발생했다.";
}
