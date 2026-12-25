import "@testing-library/jest-dom/vitest";
import { afterEach } from "vitest";
import { cleanup } from "@testing-library/react";
import { resetAksi } from "../lib/actions";

afterEach(() => {
  cleanup();
  document.body.innerHTML = "";
  // Operasi yang sengaja dibiarkan menggantung oleh sebuah test tidak boleh mengunci test berikutnya.
  resetAksi();
});

// jsdom tidak punya ResizeObserver; tanstack-virtual memakainya.
class ResizeObserverPalsu {
  observe() {}
  unobserve() {}
  disconnect() {}
}
(globalThis as unknown as { ResizeObserver: unknown }).ResizeObserver = ResizeObserverPalsu;

// jsdom tidak punya tata letak: beri jendela gulir tinggi tetap supaya daftar virtual punya viewport.
Object.defineProperty(HTMLElement.prototype, "offsetHeight", { configurable: true, get: () => 400 });
Object.defineProperty(HTMLElement.prototype, "offsetWidth", { configurable: true, get: () => 800 });
Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 400 });
Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 800 });
Element.prototype.scrollIntoView = () => {};
// jsdom tidak punya Element.scrollTo: terapkan ke scrollTop supaya daftar virtual ikut bergulir.
Element.prototype.scrollTo = function (this: Element, opsi?: ScrollToOptions | number) {
  const top = typeof opsi === "object" ? (opsi.top ?? 0) : 0;
  Object.defineProperty(this, "scrollTop", { configurable: true, writable: true, value: top });
} as typeof Element.prototype.scrollTo;

// jsdom mengabaikan `inert`; browser sungguhan menolak fokus ke elemen di dalamnya. Tirukan supaya test tidak
// lulus karena fokus yang tidak mungkin terjadi.
const fokusAsli = HTMLElement.prototype.focus;
HTMLElement.prototype.focus = function (this: HTMLElement, opsi?: FocusOptions) {
  if (this.closest("[inert]")) return;
  fokusAsli.call(this, opsi);
};
