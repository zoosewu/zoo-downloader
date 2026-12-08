/*! Zoo Downloader web buttons v1 | MIT License | https://github.com/zoosewu/zoo-downloader/tree/main/site */
// Buttons that open Zoo Downloader to install a site module or add a module source. Load once:
//
//   <script src="https://zoosewu.github.io/zoo-downloader/v1/zoo-downloader.js" defer></script>
//
//   <zoo-install source="owner/repo" module="baidu"></zoo-install>
//   <zoo-add-source source="owner/repo"></zoo-add-source>
//   <zoo-catalog source="owner/repo"></zoo-catalog>   every module of a source, each with a button
//
// A marketplace's whole page: ZooDownloader.page({ source, title, description }) fills the
// page with ./page.html and the source's modules (see ../template/index.html).
//
// `source` is a GitHub owner/repo or the https:// URL of a zoo-marketplace.json. Optional
// attributes: `variant="outlined"` (buttons), `label` (button text). Text follows the closest
// `lang` attribute, else the browser's language. Colors can be overridden with the CSS custom
// properties --zoo-primary and --zoo-on-primary on the element.
//
// A browser does not tell a page whether an app opened. After a click that seems to have done
// nothing, the button offers the download instead.
//
// Places that run no scripts (a GitHub README) link to the page that does this instead:
// ZooDownloader.pageUrl(source, module), with a badge image from ./badges/.
//
// Versions: everything under v1/ (this file, page.html, open/, badges/) keeps working as it is; changes
// that would break a page go to v2/ beside it.
(function () {
  'use strict';
  if (window.ZooDownloader) return; // loaded twice

  const HOME = 'https://zoosewu.github.io/zoo-downloader/';
  const DOWNLOAD = 'https://github.com/zoosewu/zoo-downloader/releases/latest';
  const CATALOG_FILE = 'zoo-marketplace.json';

  const TEXT = {
    en: {
      install: 'Install with Zoo Downloader',
      addSource: 'Add to Zoo Downloader',
      notOpened: 'Nothing happened?',
      download: 'Get Zoo Downloader',
      loading: 'Loading modules…',
      failed: 'Cannot read the module list.',
      empty: 'No modules yet.',
      pageTitle: 'Zoo Downloader modules',
      get: 'Don’t have Zoo Downloader yet?',
    },
    'zh-TW': {
      install: '用 Zoo Downloader 安裝',
      addSource: '加入 Zoo Downloader',
      notOpened: '沒有反應？',
      download: '下載 Zoo Downloader',
      loading: '正在讀取模組…',
      failed: '無法讀取模組清單。',
      empty: '還沒有模組。',
      pageTitle: 'Zoo Downloader 模組',
      get: '還沒安裝 Zoo Downloader？',
    },
    ja: {
      install: 'Zoo Downloader でインストール',
      addSource: 'Zoo Downloader に追加',
      notOpened: '反応がない場合は',
      download: 'Zoo Downloader をダウンロード',
      loading: 'モジュールを読み込み中…',
      failed: 'モジュール一覧を読み込めません。',
      empty: 'モジュールはまだありません。',
      pageTitle: 'Zoo Downloader モジュール',
      get: 'Zoo Downloader をお持ちでない場合は',
    },
  };

  /** The language for `el`: its closest `lang`, else the browser's; English otherwise. */
  function language(el) {
    const own = el && el.closest && el.closest('[lang]');
    const wanted = [own && own.getAttribute('lang')].concat(navigator.languages || [navigator.language]);
    for (const tag of wanted) {
      const t = String(tag || '').toLowerCase();
      if (t.startsWith('zh')) return 'zh-TW';
      if (t.startsWith('ja')) return 'ja';
      if (t.startsWith('en')) return 'en';
    }
    return 'en';
  }

  const text = (el, key) => TEXT[language(el)][key];
  const enc = encodeURIComponent;

  /** `owner/repo` from a github.com URL or as is. */
  function github(source) {
    const m = /^(?:https:\/\/github\.com\/)?([\w.-]+)\/([\w.-]+?)\/?$/.exec(String(source).trim());
    return m ? m[1] + '/' + m[2] : null;
  }

  /** On a GitHub Pages site (owner.github.io/repo/), that repository. */
  function pagesRepo(loc) {
    const m = /^([\w-]+)\.github\.io$/i.exec(loc.hostname);
    if (!m) return null;
    const repo = loc.pathname.split('/').filter(Boolean)[0];
    return m[1] + '/' + (repo || m[1] + '.github.io');
  }

  /** A source's parsed zoo-marketplace.json; throws when it cannot be read. */
  async function readCatalog(source) {
    const response = await fetch(api.catalogUrl(source), { cache: 'no-cache' });
    if (!response.ok) throw new Error(String(response.status));
    return response.json();
  }

  /** Where a module is on a page made by `page()`. */
  const moduleAnchor = (id) => 'module-' + id;

  const api = {
    /** `zoo-downloader-dev` opens a development build. */
    scheme: 'zoo-downloader',
    download: DOWNLOAD,
    language,
    installLink: (source, module) => `${api.scheme}://module/install?source=${enc(source)}&id=${enc(module)}`,
    addSourceLink: (source) => `${api.scheme}://source/add?location=${enc(source)}`,
    /** The page that opens the app, for places that run no scripts. No module: add the source. */
    pageUrl(source, module) {
      const query = new URLSearchParams(module ? { source, module } : { source });
      return HOME + 'v1/open/?' + query;
    },
    /** Where a source's catalog is read from. */
    catalogUrl(source) {
      const repo = github(source);
      return repo ? `https://raw.githubusercontent.com/${repo}/HEAD/${CATALOG_FILE}` : String(source).trim();
    },
    /**
     * A source's own page: its catalog's `homepage` (https only), else its GitHub repository.
     * `catalog` is the parsed zoo-marketplace.json, or null when it could not be read.
     */
    homepageOf(source, catalog) {
      const home = catalog && typeof catalog.homepage === 'string' ? catalog.homepage.trim() : '';
      if (/^https:\/\/[^\s/]+/i.test(home)) return home;
      const repo = github(source);
      return repo ? 'https://github.com/' + repo : null;
    },
    /** `homepageOf` after reading the source's catalog. */
    async homepage(source) {
      let catalog = null;
      try {
        catalog = await readCatalog(source);
      } catch (e) {
        // Unreadable: the repository is still a way back.
      }
      return api.homepageOf(source, catalog);
    },
    /** `home` pointing at `module` on it, when the page made by `page()` lists it. */
    moduleOn(home, module) {
      return module && !home.includes('#') ? home + '#' + moduleAnchor(module) : home;
    },
    /**
     * Fill a marketplace's page from the template (./page.html): `title` and `description`
     * (text, or text per language: { en, 'zh-TW', ja }), then every module of `source` with
     * its install button. `source` defaults to the GitHub Pages site's repository, `into` to
     * the body. Resolves when the modules are listed (or could not be read).
     */
    async page({ source = pagesRepo(window.location), title, description, into = document.body } = {}) {
      const lang = language(into);
      const t = TEXT[lang];
      const local = (v) => (v && typeof v === 'object' ? v[lang] || v.en || Object.values(v)[0] : v) || '';
      const template = document.createElement('template');
      try {
        const response = await fetch(HOME + 'v1/page.html');
        if (!response.ok) throw new Error(String(response.status));
        template.innerHTML = await response.text();
      } catch (e) {
        into.textContent = t.failed;
        return;
      }
      if (!document.documentElement.lang) document.documentElement.lang = lang;
      const page = template.content;
      const slot = (root, name) => root.querySelector(`[data-zoo="${name}"]`);
      const button = (tag, module) => {
        const el = document.createElement(tag);
        el.setAttribute('source', source);
        if (module) el.setAttribute('module', module);
        el.setAttribute('lang', lang);
        return el;
      };
      for (const el of page.querySelectorAll('[data-text]')) el.textContent = t[el.dataset.text];
      slot(page, 'title').textContent = local(title) || t.pageTitle;
      document.title = document.title || slot(page, 'title').textContent;
      const intro = local(description);
      if (intro) slot(page, 'intro').textContent = intro;
      else slot(page, 'intro').remove();
      slot(page, 'download').href = DOWNLOAD;
      const status = slot(page, 'status');
      const list = slot(page, 'modules');
      const row = slot(page, 'module');
      if (source) {
        const add = button('zoo-add-source');
        add.setAttribute('variant', 'outlined'); // the install buttons come first
        slot(page, 'add-source').append(add);
      }
      into.replaceChildren(page);
      if (!source) return;

      status.textContent = t.loading;
      let catalog;
      try {
        catalog = await readCatalog(source);
      } catch (e) {
        status.textContent = t.failed;
        return;
      }
      const modules = Array.isArray(catalog.modules) ? catalog.modules : [];
      status.textContent = modules.length ? '' : t.empty;
      for (const m of modules) {
        const item = row.content.firstElementChild.cloneNode(true);
        item.id = moduleAnchor(m.id);
        slot(item, 'id').textContent = m.id;
        slot(item, 'version').textContent = m.version ? 'v' + m.version : '';
        slot(item, 'description').textContent = m.description || '';
        slot(item, 'install').append(button('zoo-install', m.id));
        list.append(item);
      }
      // Added after the page loaded: the browser did not go to the #module- it was sent to.
      const target = location.hash && document.getElementById(decodeURIComponent(location.hash.slice(1)));
      if (target) {
        target.classList.add('zoo-target');
        target.scrollIntoView({ block: 'center' });
      }
    },
    /**
     * Open a zoo-downloader:// link. Resolves true when the page lost focus within `wait` ms
     * (the browser asked, or the app came up), false when nothing seems to have happened.
     * A guess: browsers do not say whether an app opened.
     */
    open(link, wait = 1500) {
      return new Promise((resolve) => {
        const left = () => end(true);
        const hidden = () => document.visibilityState === 'hidden' && end(true);
        const timer = setTimeout(() => end(false), wait);
        function end(opened) {
          clearTimeout(timer);
          window.removeEventListener('blur', left);
          document.removeEventListener('visibilitychange', hidden);
          resolve(opened);
        }
        window.addEventListener('blur', left);
        document.addEventListener('visibilitychange', hidden);
        window.location.href = link;
      });
    },
    pagesRepo,
  };

  const icon = (paths) =>
    '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">' +
    paths + '</svg>';
  const ICONS = {
    install: icon('<path d="M12 3.5v11"/><path d="m7.5 10.5 4.5 4.5 4.5-4.5"/><path d="M4.5 15.5v2.5a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-2.5"/>'),
    addSource: icon('<path d="M12 5v14"/><path d="M5 12h14"/>'),
  };

  // The app's look (brand teal, small radius, no shadow), sized for the web.
  const STYLE = `
    :host {
      --zoo-primary: hsl(165, 72%, 33%);
      --zoo-on-primary: #fff;
      --zoo-muted: hsl(220, 6%, 38%);
      --zoo-line: hsla(220, 15%, 15%, 0.12);
      display: inline-block;
      font: 500 14px/1.45 "Segoe UI Variable Text", "Segoe UI", -apple-system, BlinkMacSystemFont, Roboto, sans-serif;
    }
    @media (prefers-color-scheme: dark) {
      :host {
        --zoo-primary: hsl(165, 62%, 58%);
        --zoo-on-primary: hsl(220, 10%, 9%);
        --zoo-muted: hsl(220, 5%, 64%);
        --zoo-line: hsla(220, 10%, 80%, 0.14);
      }
    }
    button {
      display: inline-flex; align-items: center; gap: 8px;
      padding: 8px 16px; border: 1px solid var(--zoo-primary); border-radius: 6px;
      background: var(--zoo-primary); color: var(--zoo-on-primary);
      font: inherit; white-space: nowrap; cursor: pointer;
      transition: background-color .15s, box-shadow .15s;
    }
    button:hover { background: color-mix(in srgb, var(--zoo-primary) 88%, #000); }
    button:active { background: color-mix(in srgb, var(--zoo-primary) 78%, #000); }
    button:focus-visible { outline: none; box-shadow: 0 0 0 3px color-mix(in srgb, var(--zoo-primary) 35%, transparent); }
    :host([variant="outlined"]) button { background: transparent; color: var(--zoo-primary); }
    :host([variant="outlined"]) button:hover { background: color-mix(in srgb, var(--zoo-primary) 8%, transparent); }
    .hint { display: block; margin-top: 6px; font-size: 12.5px; font-weight: 400; color: var(--zoo-muted); }
    .hint[hidden] { display: none; }
    a { color: var(--zoo-primary); font-weight: 500; text-decoration: none; }
    a:hover { text-decoration: underline; }
  `;

  /** A button that opens a zoo-downloader:// link, then offers the download if nothing happened. */
  class LinkButton extends HTMLElement {
    static get observedAttributes() {
      return ['source', 'module', 'label', 'lang'];
    }
    connectedCallback() {
      if (!this.shadowRoot) {
        const root = this.attachShadow({ mode: 'open' });
        root.innerHTML = `<style>${STYLE}</style><button type="button" part="button">${ICONS[this.labelKey]}<span></span></button>` +
          `<span class="hint" hidden><span></span> <a target="_blank" rel="noopener"></a></span>`;
        root.querySelector('button').addEventListener('click', () => this.launch());
      }
      this.render();
    }
    attributeChangedCallback() {
      if (this.shadowRoot) this.render();
    }
    render() {
      const root = this.shadowRoot;
      root.querySelector('button span').textContent = this.getAttribute('label') || text(this, this.labelKey);
      root.querySelector('.hint > span').textContent = text(this, 'notOpened');
      const download = root.querySelector('.hint a');
      download.textContent = text(this, 'download');
      download.href = DOWNLOAD;
    }
    async launch() {
      const link = this.link();
      if (!link) return;
      const opened = await api.open(link);
      this.shadowRoot.querySelector('.hint').hidden = opened;
    }
  }

  class InstallButton extends LinkButton {
    get labelKey() {
      return 'install';
    }
    link() {
      const source = this.getAttribute('source');
      const module = this.getAttribute('module');
      return source && module ? api.installLink(source, module) : null;
    }
  }

  class AddSourceButton extends LinkButton {
    get labelKey() {
      return 'addSource';
    }
    link() {
      const source = this.getAttribute('source');
      return source ? api.addSourceLink(source) : null;
    }
  }

  /** Every module of a source with its install button. No `source` on a GitHub Pages site: its repository. */
  class Catalog extends HTMLElement {
    connectedCallback() {
      if (this.shadowRoot) return;
      const root = this.attachShadow({ mode: 'open' });
      root.innerHTML = `<style>${STYLE}
        :host { display: block; }
        ul { list-style: none; margin: 16px 0 0; padding: 0; display: grid; gap: 8px; }
        li { display: flex; align-items: center; gap: 16px; padding: 12px 16px; border: 1px solid var(--zoo-line); border-radius: 8px; }
        .info { flex: 1; min-width: 0; }
        .name { font-weight: 600; }
        .version, .description, .status { font-weight: 400; color: var(--zoo-muted); }
        .version { margin-left: 6px; font-size: 12.5px; }
        .description { display: block; font-size: 13px; overflow-wrap: anywhere; }
        @media (max-width: 480px) { li { flex-direction: column; align-items: stretch; } }
      </style><div class="status"></div>`;
      this.load();
    }
    async load() {
      const root = this.shadowRoot;
      const status = root.querySelector('.status');
      const source = this.getAttribute('source') || pagesRepo(window.location);
      if (!source) return;
      status.textContent = text(this, 'loading');
      let catalog;
      try {
        catalog = await readCatalog(source);
      } catch (e) {
        status.textContent = text(this, 'failed');
        return;
      }
      const modules = Array.isArray(catalog.modules) ? catalog.modules : [];
      status.textContent = modules.length ? '' : text(this, 'empty');
      const add = document.createElement('zoo-add-source');
      add.setAttribute('source', source);
      add.setAttribute('variant', 'outlined');
      // Inside this shadow root the buttons cannot see the page's `lang`.
      add.setAttribute('lang', language(this));
      status.before(add);
      const list = document.createElement('ul');
      for (const m of modules) {
        const item = document.createElement('li');
        const info = item.appendChild(document.createElement('div'));
        info.className = 'info';
        const name = info.appendChild(document.createElement('span'));
        name.className = 'name';
        name.textContent = m.id;
        const version = info.appendChild(document.createElement('span'));
        version.className = 'version';
        version.textContent = m.version ? 'v' + m.version : '';
        if (m.description) {
          const description = info.appendChild(document.createElement('span'));
          description.className = 'description';
          description.textContent = m.description;
        }
        const button = item.appendChild(document.createElement('zoo-install'));
        button.setAttribute('source', source);
        button.setAttribute('module', m.id);
        button.setAttribute('lang', language(this));
        list.appendChild(item);
      }
      root.appendChild(list);
    }
  }

  window.ZooDownloader = api;
  const define = (name, element) => customElements.get(name) || customElements.define(name, element);
  define('zoo-install', InstallButton);
  define('zoo-add-source', AddSourceButton);
  define('zoo-catalog', Catalog);
})();
