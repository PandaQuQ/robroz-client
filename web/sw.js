/* robroz web service worker: app-shell cache, Web Push, notification clicks.
 * Plain JS, same-origin, scope "/". Never caches /api/* and never stores tokens. */
'use strict';

var CACHE_VERSION = 'v1';
var CACHE_PREFIX = 'robroz-shell-';
var CACHE_NAME = CACHE_PREFIX + CACHE_VERSION;
var SHELL_STATIC = [
  '/',
  '/manifest.webmanifest',
  '/assets/icons/icon-192.png',
  '/assets/icons/icon-512.png',
  '/assets/icons/icon-maskable-512.png',
  '/assets/icons/apple-touch-icon.png'
];

function isApi(url) {
  return url.pathname === '/api' || url.pathname.indexOf('/api/') === 0;
}

function sameOrigin(url) {
  return url.origin === self.location.origin;
}

// Hashed Trunk output (wasm/js/css) and fonts are the only runtime-cached files.
function isShellAsset(url) {
  if (!sameOrigin(url) || isApi(url)) return false;
  return /\.(wasm|js|css|woff2?|ttf|otf)$/i.test(url.pathname) ||
    url.pathname.indexOf('/assets/') === 0 ||
    url.pathname === '/manifest.webmanifest';
}

function shellUrlsFromHtml(html, base) {
  var urls = [];
  var re = /(?:src|href)=["']([^"']+)["']/gi;
  var m;
  while ((m = re.exec(html))) {
    try {
      var u = new URL(m[1], base);
      if (isShellAsset(u) && urls.indexOf(u.href) === -1) urls.push(u.href);
    } catch (e) { /* ignore */ }
  }
  return urls;
}

function precache() {
  return caches.open(CACHE_NAME).then(function (cache) {
    return fetch('/', { credentials: 'same-origin', cache: 'no-cache' }).then(function (res) {
      if (!res.ok) return;
      var copy = res.clone();
      return cache.put('/', res).then(function () { return copy.text(); }).then(function (html) {
        var urls = shellUrlsFromHtml(html, self.location.origin + '/');
        return Promise.all(SHELL_STATIC.concat(urls).map(function (u) {
          return cache.add(new Request(u, { credentials: 'same-origin', cache: 'reload' })).catch(function () {});
        }));
      });
    }).catch(function () {});
  });
}

self.addEventListener('install', function (event) {
  event.waitUntil(precache().then(function () { return self.skipWaiting(); }));
});

self.addEventListener('activate', function (event) {
  event.waitUntil(caches.keys().then(function (keys) {
    return Promise.all(keys.map(function (k) {
      if (k.indexOf(CACHE_PREFIX) === 0 && k !== CACHE_NAME) return caches.delete(k);
    }));
  }).then(function () { return self.clients.claim(); }));
});

self.addEventListener('fetch', function (event) {
  var req = event.request;
  if (req.method !== 'GET') return;
  var url;
  try { url = new URL(req.url); } catch (e) { return; }
  if (!sameOrigin(url) || isApi(url)) return; // network only
  if (req.headers.has('Authorization')) return;

  if (req.mode === 'navigate') {
    // Network first so a new deploy is picked up; cached shell when offline.
    event.respondWith(fetch(req).then(function (res) {
      if (res.ok && url.pathname === '/') {
        var copy = res.clone();
        caches.open(CACHE_NAME).then(function (c) { c.put('/', copy); });
      }
      return res;
    }).catch(function () {
      return caches.match('/', { cacheName: CACHE_NAME }).then(function (hit) {
        return hit || Response.error();
      });
    }));
    return;
  }

  if (!isShellAsset(url)) return;
  event.respondWith(caches.open(CACHE_NAME).then(function (cache) {
    return cache.match(req).then(function (hit) {
      if (hit) return hit;
      return fetch(req).then(function (res) {
        if (res.ok && res.type === 'basic') cache.put(req, res.clone());
        return res;
      });
    });
  }));
});

/* ---- Push ---- */

var KINDS = {
  approval_needed: { zh: '需要你审批', en: 'Needs your approval' },
  delegation_approval: { zh: '委派任务需要你审批', en: 'Delegated task needs your approval' },
  option_board: { zh: '选项板等待你选择', en: 'Option board waiting for your choice' },
  delivery: { zh: '有新的回复', en: 'New reply' }
};
var ID_RE = /^[A-Za-z0-9_:.-]{1,128}$/;

function pushLang() {
  var langs = (self.navigator && (self.navigator.languages || [self.navigator.language])) || [];
  for (var i = 0; i < langs.length; i++) {
    var l = String(langs[i] || '').toLowerCase();
    if (l.indexOf('zh') === 0) return 'zh';
    if (l.indexOf('en') === 0) return 'en';
  }
  return 'zh';
}

// Returns {kind,title,groupName,groupId,eventId} or null.
function parsePushPayload(data) {
  var obj = null;
  if (!data) return null;
  try { obj = data.json(); } catch (e) {
    try { obj = JSON.parse(data.text()); } catch (e2) { return null; }
  }
  if (!obj || typeof obj !== 'object' || Array.isArray(obj)) return null;
  if (obj.v !== 1) return null;
  if (typeof obj.kind !== 'string' || !Object.prototype.hasOwnProperty.call(KINDS, obj.kind)) return null;
  if (typeof obj.groupId !== 'string' || !ID_RE.test(obj.groupId)) return null;
  var eventId = null;
  if (obj.eventId !== undefined && obj.eventId !== null) {
    if (typeof obj.eventId !== 'string' || !ID_RE.test(obj.eventId)) return null;
    eventId = obj.eventId;
  }
  var title = typeof obj.title === 'string' ? obj.title.trim() : '';
  var groupName = typeof obj.groupName === 'string' ? obj.groupName.trim() : '';
  return { kind: obj.kind, title: title, groupName: groupName, groupId: obj.groupId, eventId: eventId };
}

function notificationFor(p, lang) {
  var text = KINDS[p.kind] || KINDS.delivery;
  var kindText = lang === 'en' ? text.en : text.zh;
  var title = p.title || kindText;
  if (lang === 'en' && (!p.title || p.title === text.zh)) title = text.en;
  var group = p.groupName || (lang === 'en' ? 'Group' : '群组');
  return {
    title: title,
    options: {
      body: group + ' · ' + kindText,
      tag: 'robroz:' + p.groupId + ':' + p.kind,
      renotify: true,
      icon: '/assets/icons/icon-192.png',
      badge: '/assets/icons/icon-192.png',
      data: { groupId: p.groupId, eventId: p.eventId }
    }
  };
}

function deepLink(groupId, eventId) {
  var q = '/?group=' + encodeURIComponent(groupId);
  if (eventId) q += '&event=' + encodeURIComponent(eventId);
  return q;
}

self.addEventListener('push', function (event) {
  var p = parsePushPayload(event.data);
  var lang = pushLang();
  if (!p) {
    // Still show something: userVisibleOnly subscriptions require a notification.
    event.waitUntil(self.registration.showNotification('robroz', {
      body: lang === 'en' ? 'New notification' : '有新通知',
      tag: 'robroz:generic',
      icon: '/assets/icons/icon-192.png',
      data: {}
    }));
    return;
  }
  var n = notificationFor(p, lang);
  event.waitUntil(self.registration.showNotification(n.title, n.options));
});

self.addEventListener('notificationclick', function (event) {
  event.notification.close();
  var d = event.notification.data || {};
  var target = d.groupId ? deepLink(d.groupId, d.eventId) : '/';
  event.waitUntil(self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then(function (list) {
    for (var i = 0; i < list.length; i++) {
      var c = list[i];
      var u;
      try { u = new URL(c.url); } catch (e) { continue; }
      if (u.origin !== self.location.origin) continue;
      return Promise.resolve(c.focus()).then(function (focused) {
        var client = focused || c;
        if (d.groupId && 'postMessage' in client) {
          client.postMessage({ type: 'robroz-open', groupId: d.groupId, eventId: d.eventId || null });
        }
        return client;
      });
    }
    return self.clients.openWindow(target);
  }));
});

function b64urlToBytes(s) {
  var pad = '='.repeat((4 - (s.length % 4)) % 4);
  var b64 = (s + pad).replace(/-/g, '+').replace(/_/g, '/');
  var raw = atob(b64);
  var out = new Uint8Array(raw.length);
  for (var i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
  return out;
}

self.addEventListener('pushsubscriptionchange', function (event) {
  event.waitUntil((function () {
    var old = event.oldSubscription;
    var keyPromise = old && old.options && old.options.applicationServerKey
      ? Promise.resolve(old.options.applicationServerKey)
      : fetch('/api/push/vapid-public-key', { credentials: 'same-origin', cache: 'no-store' })
          .then(function (r) { return r.ok ? r.json() : null; })
          .then(function (j) { return j && j.publicKey ? b64urlToBytes(j.publicKey) : null; });
    return keyPromise.then(function (key) {
      if (!key) return null;
      return self.registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
    }).then(function (sub) {
      if (!sub) return null;
      // Same-origin session cookie/token is not available here; the page re-registers
      // on next load. Try with cookies only.
      return fetch('/api/me/push-subscriptions', {
        method: 'POST',
        credentials: 'same-origin',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(sub.toJSON())
      }).catch(function () {});
    }).then(function () {
      return self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then(function (list) {
        list.forEach(function (c) { c.postMessage({ type: 'robroz-push-resubscribed' }); });
      });
    }).catch(function () {});
  })());
});
