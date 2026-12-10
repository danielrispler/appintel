export default function hash(value: unknown) {
  return String(value).length.toString(16);
}
