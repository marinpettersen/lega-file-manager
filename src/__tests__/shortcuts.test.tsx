import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { isTypingTarget, useShortcut } from "../lib/shortcuts";
import { ConfirmDialog } from "../components/ConfirmDialog";

function Pintasan({ fn, keys = "Delete", opsi }: { fn: () => void; keys?: string; opsi?: Parameters<typeof useShortcut>[2] }) {
  useShortcut(keys, fn, opsi);
  return (
    <div>
      <input aria-label="Cari" />
      <textarea aria-label="Catatan" />
      <select aria-label="Urut"><option>a</option></select>
      <div aria-label="Sunting" contentEditable suppressContentEditableWarning role="textbox" />
      <button>Aksi</button>
    </div>
  );
}

describe("pintasan keyboard", () => {
  it("ru6_isTypingTarget_mengenali_kolom_isian", () => {
    render(<Pintasan fn={() => {}} />);
    expect(isTypingTarget(screen.getByLabelText("Cari"))).toBe(true);
    expect(isTypingTarget(screen.getByLabelText("Catatan"))).toBe(true);
    expect(isTypingTarget(screen.getByLabelText("Urut"))).toBe(true);
    expect(isTypingTarget(screen.getByRole("textbox", { name: "Sunting" }))).toBe(true);
    expect(isTypingTarget(screen.getByRole("button", { name: "Aksi" }))).toBe(false);
    expect(isTypingTarget(document.body)).toBe(false);
  });

  it("ru6_tombol_tunggal_Del_dan_Backspace_aktif_di_luar_kolom_isian", () => {
    const del = vi.fn();
    const back = vi.fn();
    render(<><Pintasan fn={del} keys="Delete" /><Pintasan fn={back} keys="Backspace" /></>);
    fireEvent.keyDown(document.body, { key: "Delete" });
    fireEvent.keyDown(screen.getAllByRole("button", { name: "Aksi" })[0], { key: "Backspace" });
    expect(del).toHaveBeenCalledTimes(1);
    expect(back).toHaveBeenCalledTimes(1);
  });

  it("ru6_tombol_tunggal_tidak_aktif_saat_mengetik", () => {
    const del = vi.fn();
    const back = vi.fn();
    render(<><Pintasan fn={del} keys="Delete" /><Pintasan fn={back} keys="Backspace" /></>);
    for (const nama of ["Cari", "Catatan", "Urut"]) {
      const el = screen.getAllByLabelText(nama)[0];
      el.focus();
      fireEvent.keyDown(el, { key: "Delete" });
      fireEvent.keyDown(el, { key: "Backspace" });
    }
    const sunting = screen.getAllByRole("textbox", { name: "Sunting" })[0];
    fireEvent.keyDown(sunting, { key: "Backspace" });
    expect(del).not.toHaveBeenCalled();
    expect(back).not.toHaveBeenCalled();
  });

  it("ru6_tombol_tunggal_tidak_aktif_saat_dialog_terbuka", () => {
    const del = vi.fn();
    function Layar() {
      const [buka, setBuka] = useState(true);
      return (
        <>
          <Pintasan fn={del} />
          <ConfirmDialog open={buka} onClose={() => setBuka(false)} onConfirm={() => {}} title="Hapus?" confirmLabel="Pindahkan ke Recycle Bin" />
        </>
      );
    }
    render(<Layar />);
    fireEvent.keyDown(document.body, { key: "Delete" });
    fireEvent.keyDown(screen.getByRole("alertdialog"), { key: "Delete" });
    expect(del).not.toHaveBeenCalled();
    fireEvent.keyDown(screen.getByRole("alertdialog"), { key: "Escape" });
    fireEvent.keyDown(document.body, { key: "Delete" });
    expect(del).toHaveBeenCalledTimes(1); // setelah dialog tutup, aktif lagi
  });

  it("ru6_tombol_ditahan_tidak_mengulang_dan_pengubah_dibedakan", () => {
    const del = vi.fn();
    const undo = vi.fn();
    render(<><Pintasan fn={del} keys="Delete" /><Pintasan fn={undo} keys="ctrl+z" /></>);
    fireEvent.keyDown(document.body, { key: "Delete", repeat: true });
    fireEvent.keyDown(document.body, { key: "Delete", ctrlKey: true });
    fireEvent.keyDown(document.body, { key: "Delete", shiftKey: true });
    expect(del).not.toHaveBeenCalled();
    fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
    fireEvent.keyDown(document.body, { key: "Z", ctrlKey: true });
    expect(undo).toHaveBeenCalledTimes(2);
    fireEvent.keyDown(document.body, { key: "z" });
    expect(undo).toHaveBeenCalledTimes(2);
  });

  it("ru6_r35_ctrl_z_tidak_mencuri_undo_bawaan_kolom_isian", () => {
    const undo = vi.fn();
    render(<Pintasan fn={undo} keys="ctrl+z" />);
    const kolom = screen.getByLabelText("Cari");
    fireEvent.keyDown(kolom, { key: "z", ctrlKey: true });
    expect(undo).not.toHaveBeenCalled();
  });

  it("ru6_komposisi_ime_diabaikan_dan_Escape_boleh_saat_mengetik_bila_diminta", () => {
    const del = vi.fn();
    const esc = vi.fn();
    render(<><Pintasan fn={del} keys="Delete" /><Pintasan fn={esc} keys="Escape" opsi={{ allowTyping: true }} /></>);
    fireEvent.keyDown(document.body, { key: "Delete", isComposing: true });
    expect(del).not.toHaveBeenCalled();
    const kolom = screen.getAllByLabelText("Cari")[1];
    fireEvent.keyDown(kolom, { key: "Escape" });
    expect(esc).toHaveBeenCalledTimes(1);
  });
});
