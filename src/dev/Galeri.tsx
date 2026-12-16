/** Galeri komponen untuk pemeriksaan visual di browser (hanya dev, lewat ?galeri). */
import { useState } from "react";
import { Play, Trash2 } from "lucide-react";
import { BottomBar } from "../components/Shell";
import { Button } from "../components/Button";
import { Checkbox } from "../components/Checkbox";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Key } from "../components/Key";
import { Meter } from "../components/Meter";
import { Num } from "../components/Num";
import { PathText } from "../components/PathText";
import { Radio } from "../components/Radio";
import { Switch } from "../components/Switch";
import { VirtualList } from "../components/VirtualList";
import { longPath } from "./data";
import { useApp } from "../lib/store";
import { formatCount } from "../lib/format";

export function Galeri() {
  const [buka, setBuka] = useState(false);
  const [cek, setCek] = useState(true);
  const [pilih, setPilih] = useState("a");
  const [sw, setSw] = useState(true);
  const [aktif, setAktif] = useState(0);
  const paths = Array.from({ length: 8 }, (_, i) => longPath("D:\\", i));
  return (
    <div className="flex max-w-[960px] flex-col gap-6">
      <h1 className="text-title font-semibold">Galeri komponen</h1>
      <section className="flex flex-wrap items-center gap-2">
        <Button kind="primary" icon={Play}>Pindai</Button>
        <Button>Pilih folder</Button>
        <Button kind="secondary" keycap="Esc">Batal</Button>
        <Button kind="dangerOutline" icon={Trash2} keycap="Del">Pindahkan ke Recycle Bin</Button>
        <Button kind="ghost">Lewati grup</Button>
        <Button kind="primary" loading>Memproses</Button>
        <Button disabled>Nonaktif</Button>
        <Button onClick={() => setBuka(true)}>Buka dialog konfirmasi</Button>
        <Button onClick={() => useApp.getState().pushToast({ figure: "4,2 GB", message: "dibebaskan", detail: "3 file dipindahkan ke Recycle Bin", actionLabel: "Urungkan" })}>Toast dibebaskan</Button>
        <Button onClick={() => useApp.getState().pushToast({ message: "4,2 GB dipindahkan ke Recycle Bin", actionLabel: "Urungkan" })}>Toast hapus</Button>
        <Button onClick={() => useApp.getState().pushToast({ tone: "error", message: "Gagal mengosongkan Recycle Bin." })}>Toast galat</Button>
      </section>
      <section className="flex flex-wrap items-center gap-6">
        <Checkbox checked={cek} onChange={setCek} label="Pilih semua" />
        <Checkbox checked={false} indeterminate onChange={() => {}} label="Sebagian" />
        <div role="radiogroup" aria-label="Simpan salinan" className="flex gap-4">
          <Radio name="s" value="a" checked={pilih === "a"} onChange={setPilih} label="Terlama" />
          <Radio name="s" value="b" checked={pilih === "b"} onChange={setPilih} label="Terbaru" />
        </div>
        <Switch checked={sw} onChange={setSw} label="Cari mirip" />
        <Key>Backspace</Key>
        <Num>412.380</Num>
      </section>
      <section className="flex max-w-[480px] flex-col gap-3">
        <Meter label="Contoh" value={0.41} tone="accent" />
        <Meter label="Hampir penuh" value={0.9} tone="warn" />
        <Meter label="Tidak menentu" value={null} />
        <p className="text-small text-sec">Path panjang: <PathText path={paths[0]} max={64} /></p>
      </section>
      <section className="h-[320px] rounded-card border border-line bg-card">
        <VirtualList
          label="100.000 baris uji"
          count={100_000}
          activeIndex={aktif}
          onActiveIndexChange={setAktif}
          renderRow={(i) => (
            <div className="flex h-full items-center justify-between px-4 text-body">
              <span>Baris contoh {formatCount(i + 1)}</span>
              <Num className="text-sec">{formatCount((i * 7919) % 100_000)}</Num>
            </div>
          )}
        />
      </section>
      <BottomBar left={<>Proyek Aurora dipilih <Num className="text-sec">61,2 GB</Num></>} right={<Button kind="dangerOutline" icon={Trash2} keycap="Del">Pindahkan ke Recycle Bin</Button>} />
      <ConfirmDialog
        open={buka}
        onClose={() => setBuka(false)}
        onConfirm={() => new Promise((r) => setTimeout(r, 600))}
        title="Pindahkan 8 file ke Recycle Bin?"
        summary="Total 24,3 MB. File masih bisa dipulihkan dari Recycle Bin atau dari Riwayat selama Recycle Bin belum dikosongkan."
        paths={paths}
        note="Satu salinan di setiap grup tetap disimpan"
        confirmLabel="Pindahkan ke Recycle Bin"
      />
    </div>
  );
}
