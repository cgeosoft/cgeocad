// Runs on Cloudflare Pages before each request. The website had the host cocad.cgeosoft.com before
// version 0.9 (old name). That host sends all paths to cad.cgeosoft.com with 301. It still serves
// /schema/*, because the model files of version 0.8 name the schema at the old address.

const OLD_HOST = "cocad.cgeosoft.com";
const NEW_HOST = "cad.cgeosoft.com";

export function target(href) {
  const url = new URL(href);
  if (url.hostname !== OLD_HOST || url.pathname.startsWith("/schema/")) {
    return null;
  }
  url.protocol = "https:";
  url.hostname = NEW_HOST;
  url.port = "";
  return url.toString();
}

export async function onRequest(context) {
  const to = target(context.request.url);
  return to ? Response.redirect(to, 301) : context.next();
}
