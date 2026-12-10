"use server";
import { db } from "~/lib/db";
import hash from "./hash";

export async function updateEmail(formData: FormData) {
  const email = formData.get("email");
  await db.user.update({ data: { email } });
  const h = hash(email);
}
