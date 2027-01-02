/** Nama folder baru diperiksa selagi diketik, dengan kalimat yang sama dengan backend; backend tetap penentu (R-23). */
export function cekNamaFolder(nama: string): string | null {
  if (!nama.trim()) return "Nama folder baru belum diisi";
  // Satuan UTF-16, seperti batas NTFS.
  if (nama.length > 255) return "Nama folder baru terlalu panjang";
  const buruk = Array.from(nama).find((c) => '<>:"/\\|?*'.includes(c) || c.charCodeAt(0) < 32);
  if (buruk !== undefined) return `Nama folder tidak boleh memuat "${buruk}"`;
  if (nama.endsWith(".") || nama.endsWith(" ")) return "Nama folder tidak boleh diakhiri titik atau spasi";
  if (/^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/.test(nama.split(".")[0].trimEnd().toLowerCase())) return `"${nama}" adalah nama yang dicadangkan Windows`;
  return null;
}
