/** Potongan path Windows yang dipakai layar. Murni. */

/** `C:\` dari `c:\Contoh`; null untuk path tanpa huruf drive (mis. UNC). */
export const driveRoot = (path: string): string | null => (/^[A-Za-z]:/.test(path) ? `${path[0].toUpperCase()}:\\` : null);

export const gabungPath = (induk: string, nama: string): string => `${induk.replace(/\\+$/, "")}\\${nama}`;

export function namaDanFolder(path: string): { nama: string; folder: string } {
  const i = path.lastIndexOf("\\");
  const folder = path.slice(0, i);
  return { nama: path.slice(i + 1), folder: folder.endsWith(":") ? `${folder}\\` : folder };
}
