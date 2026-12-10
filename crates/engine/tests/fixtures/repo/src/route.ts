import { save } from "./store";

export async function POST(req: Request) {
  const body = await req.json();
  /* café */ const email = body.email;
  await save(email);
  return new Response("ok");
}
