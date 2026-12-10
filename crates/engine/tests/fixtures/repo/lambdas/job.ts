declare const db: { insert(value: unknown): Promise<void> };

export async function handler(req: Request) {
  const data = await req.json();
  await db.insert(data);
}
