export interface TextEncoding {
  /** The name the encoding has in the WHATWG Encoding Standard. */
  readonly name: string;
  readonly label: string;
}

const COMMON: readonly TextEncoding[] = [
  { name: "windows-1252", label: "Western European (windows-1252)" },
  { name: "macintosh", label: "Western European (old Mac)" },
  { name: "windows-1250", label: "Central European (windows-1250)" },
  { name: "ISO-8859-2", label: "Central European (ISO-8859-2)" },
  { name: "ISO-8859-4", label: "Northern European (ISO-8859-4)" },
  { name: "windows-1251", label: "Cyrillic (windows-1251)" },
  { name: "KOI8-R", label: "Cyrillic (KOI8-R)" },
  { name: "KOI8-U", label: "Cyrillic (KOI8-U)" },
  { name: "ISO-8859-5", label: "Cyrillic (ISO-8859-5)" },
  { name: "IBM866", label: "Cyrillic (IBM866)" },
  { name: "windows-1253", label: "Greek (windows-1253)" },
  { name: "ISO-8859-7", label: "Greek (ISO-8859-7)" },
  { name: "windows-1254", label: "Turkish (windows-1254)" },
  { name: "windows-1257", label: "Baltic (windows-1257)" },
  { name: "windows-1255", label: "Hebrew (windows-1255)" },
  { name: "ISO-8859-8", label: "Hebrew (ISO-8859-8)" },
  { name: "windows-1256", label: "Arabic (windows-1256)" },
  { name: "ISO-8859-6", label: "Arabic (ISO-8859-6)" },
  { name: "windows-874", label: "Thai (windows-874)" },
  { name: "windows-1258", label: "Vietnamese (windows-1258)" },
  { name: "Shift_JIS", label: "Japanese (Shift_JIS)" },
  { name: "EUC-JP", label: "Japanese (EUC-JP)" },
  { name: "ISO-2022-JP", label: "Japanese (ISO-2022-JP)" },
  { name: "GBK", label: "Simplified Chinese (GBK)" },
  { name: "Big5", label: "Traditional Chinese (Big5)" },
  { name: "EUC-KR", label: "Korean (EUC-KR)" },
  { name: "UTF-16LE", label: "Unicode (UTF-16)" },
  { name: "UTF-16BE", label: "Unicode (UTF-16, big-endian)" },
  { name: "UTF-8", label: "Unicode (UTF-8)" },
];

/** The encodings to offer when `current` is in use; it is always one of them. */
export function encodingChoices(current: string): readonly TextEncoding[] {
  return COMMON.some((encoding) => encoding.name === current) ? COMMON : [{ name: current, label: current }, ...COMMON];
}
