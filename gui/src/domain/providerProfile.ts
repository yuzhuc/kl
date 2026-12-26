export type ProviderProfileError = "name-required" | "website-invalid";

export function validateProviderProfile(input: { displayName: string; website: string }): ProviderProfileError | null {
  if (!input.displayName.trim()) return "name-required";
  const website = input.website.trim();
  if (!website) return null;
  try {
    const url = new URL(website);
    if (url.protocol !== "http:" && url.protocol !== "https:") return "website-invalid";
  } catch {
    return "website-invalid";
  }
  return null;
}
