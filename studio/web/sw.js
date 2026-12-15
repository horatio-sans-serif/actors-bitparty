const cacheName = 'goatwand-studio-shell-v29';
const files = ['/', '/icon.svg', '/studio.css', '/app.js', '/scene.js'];
self.addEventListener('install', (e) =>
  e.waitUntil(
    (async () => {
      await (await caches.open(cacheName)).addAll(files);
      // A previous Studio launcher may serve this shell without the new module.
      const section = await fetch('/sections.js');
      if (section.ok) await (await caches.open(cacheName)).put('/sections.js', section);
      const sealed = await fetch('/sealed.js');
      if (sealed.ok) await (await caches.open(cacheName)).put('/sealed.js', sealed);
      await self.skipWaiting();
    })(),
  ),
);
self.addEventListener('activate', (e) =>
  e.waitUntil(
    (async () => {
      await caches.delete('goatwand-studio-shell-v28');
      await caches.delete('goatwand-studio-shell-v27');
      await caches.delete('goatwand-studio-shell-v26');
      await caches.delete('goatwand-studio-shell-v25');
      await caches.delete('goatwand-studio-shell-v24');
      await caches.delete('goatwand-studio-shell-v23');
      await caches.delete('goatwand-studio-shell-v22');
      await caches.delete('goatwand-studio-shell-v21');
      await caches.delete('goatwand-studio-shell-v20');
      await caches.delete('goatwand-studio-shell-v19');
      await caches.delete('goatwand-studio-shell-v18');
      await caches.delete('goatwand-studio-shell-v17');
      await caches.delete('goatwand-studio-shell-v16');
      await caches.delete('goatwand-studio-shell-v15');
      await caches.delete('goatwand-studio-shell-v14');
      await caches.delete('goatwand-studio-shell-v13');
      await caches.delete('goatwand-studio-shell-v12');
      await caches.delete('goatwand-studio-shell-v11');
      await caches.delete('goatwand-studio-shell-v10');
      await caches.delete('goatwand-studio-shell-v9');
      await caches.delete('goatwand-studio-shell-v8');
      await caches.delete('goatwand-studio-shell-v7');
      await caches.delete('goatwand-studio-shell-v6');
      await self.clients.claim();
    })(),
  ),
);
self.addEventListener('fetch', (e) => {
  const url = new URL(e.request.url);
  if (
    e.request.method !== 'GET' ||
    url.origin !== self.location.origin ||
    (!files.includes(url.pathname) && !['/sections.js','/sealed.js'].includes(url.pathname))
  )
    return;
  e.respondWith(
    fetch(e.request).catch(async () => (await caches.open(cacheName)).match(url.pathname)),
  );
});
