declare const db: { insert(value: unknown): Promise<void> };
export const leak = async (req: Request) => db.insert(await req.json());
