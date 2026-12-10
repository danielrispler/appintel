declare const db: { insert(value: unknown): Promise<void> };

export async function save(address: string) {
  await db.insert(address);
}
