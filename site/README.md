# Zoo Downloader on the web: for module authors

`https://zoosewu.github.io/zoo-downloader/` (this folder, deployed by `.github/workflows/pages.yml`)
has only the app's download page and what every marketplace shares:

| | |
|---|---|
| `v1/open/?source=…&module=…` | Opens the app from places that run no scripts (a README). When the app does not open, it goes on to the marketplace's page. |
| `v1/page.html` + `v1/zoo-downloader.js` | The marketplace page template and the script that fills it. |
| `v1/zoo-downloader.js` | Also the install buttons, for pages of your own. |
| `v1/badges/` | Button images for READMEs. |

Your modules are listed on **your** page, which the template makes from your `zoo-marketplace.json`.

`source` is your GitHub `owner/repo` (with `zoo-marketplace.json` at its root) or the `https://` URL of the catalog.

## Your marketplace page

1. Copy [`template/index.html`](template/index.html) to `docs/index.html` in your repository, and set its title and description.
2. Turn on GitHub Pages: branch `main`, folder `/docs`.
3. Add your page to `zoo-marketplace.json`: `"homepage": "https://owner.github.io/repo/"`.

The page is a few lines that call `ZooDownloader.page({ source, title, description })`; the look,
the module list and the install buttons come from here, so fixes reach your page without changes.
New modules show up by themselves. `title` and `description` take text or text per language
(`{ "en": "…", "zh-TW": "…", "ja": "…" }`). Each module has the anchor `#module-<id>`.

## In a README

GitHub removes app links and scripts from READMEs, so link to the page that opens the app:

```markdown
[![Install with Zoo Downloader](https://zoosewu.github.io/zoo-downloader/v1/badges/install.en.svg)](https://zoosewu.github.io/zoo-downloader/v1/open/?source=OWNER/REPO&module=MODULE-ID)

[![Add to Zoo Downloader](https://zoosewu.github.io/zoo-downloader/v1/badges/add-source.en.svg)](https://zoosewu.github.io/zoo-downloader/v1/open/?source=OWNER/REPO)
```

Badges: `install` or `add-source`, each in `en`, `zh-TW` and `ja`. When the app does not open,
that page goes on to your `homepage` (at `#module-<id>`), else your GitHub repository.

## Buttons on a page of your own

```html
<script src="https://zoosewu.github.io/zoo-downloader/v1/zoo-downloader.js" defer></script>

<zoo-install source="OWNER/REPO" module="MODULE-ID"></zoo-install>
<zoo-add-source source="OWNER/REPO"></zoo-add-source>
<zoo-catalog source="OWNER/REPO"></zoo-catalog>   <!-- every module, each with its button -->
```

Options: `variant="outlined"`, `label="…"`, `lang="en|zh-TW|ja"` (otherwise the page's or
browser's language); colors with the CSS properties `--zoo-primary` and `--zoo-on-primary`. In
scripts: `ZooDownloader.installLink(source, module)`, `addSourceLink(source)`,
`pageUrl(source, module)`, `open(link)`.

## Versions

Everything under `v1/` keeps working as it is, and fixes reach every page that uses it. A change
that would break pages goes to `v2/` beside it; `v1/` stays. Adding modules never needs a change
here.
