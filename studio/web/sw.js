const cacheName = 'goatwand-studio-shell-v1';
const files = ['/', '/icon.svg', '/studio.css', '/app.js', '/scene.js'];
self.addEventListener('install', (e) =>
  e.waitUntil(
    (async () => {
      await (await caches.open(cacheName)).addAll(files);
      await self.skipWaiting();
    })(),
  ),
);
self.addEventListener('activate', (e) => e.waitUntil(self.clients.claim()));
self.addEventListener('fetch', (e) => {
  const url = new URL(e.request.url);
  if (
    e.request.method !== 'GET' ||
    url.origin !== self.location.origin ||
    !files.includes(url.pathname)
  )
    return;
  e.respondWith(fetch(e.request).catch(() => caches.match(url.pathname)));
});
