# A website for plotkeeper and getting it found

> **Answer:** A one-page product site is the norm: 13 of 14 surveyed dev-tool sites sit on their own product domain, none on github.io. The common hero is a one-line definition, the install command or a download button, and a screenshot or HTML mockup, never a GIF. FAQs, "vs" lines and social proof are rarer. Seven of the 10 sites whose code was found keep it in the product's own repo. For search, Google gives no lever against "Did you mean PartKeepr": it auto-corrects to the most common spelling and offers the original. What works is ordinary indexing: Search Console, a sitemap, a clear title and links pointing in. Google's AI answers need nothing extra, and Google ignores `llms.txt`. Copilot uses Bing. ChatGPT names Bing only for Enterprise and Edu. Anthropic lists Brave Search among its web-search subprocessors. Bing Webmaster Tools can import a Search Console site, and IndexNow reaches Bing and Yandex but not Google. Brave has no console, only a submit-URL form, and already indexes the GitHub repo. `SoftwareApplication` markup cannot earn a rich result without real ratings or reviews. A github.io subpath loses Google's site name, its own `robots.txt` and Change of Address. `plotkeeper.dev` and `.sh` were unregistered on 2026-11-29. `plotkeeper.com` is parked for sale, and `plotkeeper.io` is a live cemetery-software product named PlotKeeper. A VS Code extension named "PlotKeeper" works in the same "understand AI-generated code" space.
> **Evidence:** Strong for Google's own rules (Search Central docs, quoted from raw pages), GitHub Pages, IndexNow, schema and registry facts, and the domain lookups (RDAP, run by command). Moderate for which index each AI engine uses: vendors name a provider only in places (Microsoft for Copilot; OpenAI for Enterprise and Edu; Anthropic's subprocessor list). Moderate for the landing-site patterns: 14 sites, with hero copy and section order read through a page summariser. Weak for "best practice" beyond those patterns: there is no primary source for landing-page copy. Nothing was submitted, registered or bought.

Research date: 2026-11-29, for #874 (part of #875). Raw notes: `local-evidence/2026-11-29-issue-874-website/reports/`:

- `landing-sites.md`: the full survey, with headers and each site's sections in order.
- `search-indexing.md`: every Google, Bing, IndexNow, Brave, OpenAI, Anthropic, schema and GitHub source, with quotes.
- `domains-and-name.md`: RDAP, WHOIS, prices and other uses of the name.
- `brave-plotkeeper.html` and `bing-plotkeeper.html`: the two result pages.

This builds on `readme-survey.md`, which covers READMEs and is not repeated here.

## 1. Where the name stands today

| Use of "plotkeeper" | Since | Source |
|---|---|---|
| plotkeeper.io: "PlotKeeper — Modern Cemetery Management Software", a live SaaS with a 14-day trial | registered 2026-03-17 | Identity Digital RDAP; `curl https://plotkeeper.io` |
| plotkeeper.com: parked; `/lander` 307s to `forsale.godaddy.com/forsale/plotkeeper.com` (price not shown) | registered 2026-07-01 (Dynadot), NS afternic.com | `rdap.org/domain/plotkeeper.com` |
| plotkeeper.net: "Plot Keeper", a Polish RPG assistant | registered 2025-09-19 | rdap.org; Brave result |
| VS Code extension `kaleem94.plot-keeper`, "PlotKeeper": "Bidirectional code review documents … Understand AI-generated or legacy codebases faster." 4 installs | published 2026-08-16 | Marketplace `extensionquery` API |
| GitHub: `EmergentKnowledgeGroup/PLOTKEEPER` (2★, "agent understandable surface for task breakdowns"), `iddv/plotkeeper` (community garden), `kennyi/plotkeeper` | 2026-03 to 2026-10 | `api.github.com/search/repositories?q=plotkeeper` |
| npm `plotkeeper`: Daniel's (0.6.0); the repo's homepage field points to npm | 2026-11-24 | `registry.npmjs.org/plotkeeper`, `gh repo view` |

What the engines return for "plotkeeper" (fetched with curl; a browser may differ):

| Engine | Result |
|---|---|
| Google | Corrects to PartKeepr (Daniel's observation, #874; curl gets a bot page) |
| Brave | No correction. 1: plotkeeper.io; 2: iddv/plotkeeper. Then a cluster of `danielrispler/plotkeeper` issues (#319 etc.) and releases v0.6.0, v0.5.0, v0.3.0, mixed in with the other uses above (`brave-plotkeeper.html`) |
| Bing | "There are no results for plotkeeper" (curl, unverified in a browser) |

So Brave has already crawled the repo, its issues and its releases. In no engine checked is the product the top result.

## 2. Landing sites of comparable tools

| Site | Hero (h1 / subline) | Install | Hero media | Docs | Domain | Host |
|---|---|---|---|---|---|---|
| [aider.chat](https://aider.chat) | "AI pair programming in your terminal" | below fold, `pip install aider-install` | video | `/docs/` | product .chat | GitHub Pages |
| [opencode.ai](https://opencode.ai) | "The open source coding agent" | below fold, curl and 4 tabs, Copy | none | `/docs` | product .ai | Cloudflare |
| [docs.astral.sh/uv](https://docs.astral.sh/uv/) | "An extremely fast Python package and project manager, written in Rust." | about a third down, curl | benchmark chart | the docs page is the landing | company subdomain | Cloudflare |
| [bun.com](https://bun.com) | "Bun is a fast JavaScript runtime & toolkit. All in one." | hero, curl tabs | benchmark chart | `/docs` | product .com | Vercel via Cloudflare |
| [zed.dev](https://zed.dev) | "Tools for building software together." | Download button | wordmark; videos lower | `/docs` | product .dev | Cloudflare |
| [ghostty.org](https://ghostty.org) | wordmark; "fast, feature-rich, and cross-platform terminal emulator" | Download button | ASCII animation | `/docs` | product .org | Vercel |
| [atuin.sh](https://atuin.sh) | "The history of everything." | hero, curl, Copy; again at the bottom | SVG illustration | `docs.atuin.sh` | product .sh | Cloudflare |
| [herdr.dev](https://herdr.dev) | "No two Herdrs look alike." / "an app for running coding agents that you shape by asking" | Download button; curl only at the bottom | screenshot mosaic | `/guide/` | product .dev | Cloudflare Pages |
| [cmux.com](https://cmux.com) | "The terminal built for multitasking, organization, and programmability." | Download for Mac | screenshot | `/docs` | product .com | Vercel |
| [workmux.dev](https://workmux.dev) | "The tmux* workflow for parallel agents." | hero, brew, curl and cargo tabs; again at the bottom | HTML terminal mockup | `/guide/`, `/llms.txt` | product .dev | GitHub Pages |
| [t3.codes](https://t3.codes) | "The open-source control plane for coding agents." | Download for macOS | screenshot | GitHub | product .codes | Vercel |
| [conductor.build](https://www.conductor.build) | "Run a team of coding agents in the cloud." | Download button | HTML UI mockups | `/docs` | product .build | Vercel via Cloudflare |
| [starship.rs](https://starship.rs) | "The minimal, blazing-fast, and infinitely customizable prompt for any shell!" | below fold, curl | logo | the docs site is the landing | product .rs | Netlify |
| [mise.jdx.dev](https://mise.jdx.dev) | "Dev tools, env vars, and tasks in one CLI" | hero, curl, Copy | config tabs; video lower | the docs site is the landing | personal subdomain | Cloudflare |

Left out: lazygit.dev (an unofficial fan site), superset.sh (now redirects to a company site), charm.sh (a company portal), warp.dev (a large company). zoxide, fzf and Claude Squad were not checked.

| Pattern (of 14) | Count |
|---|---|
| Own product domain, not github.io | 13 (mise is on a personal domain; none on github.io) |
| `og:image` / large Twitter card | 12 / 11 |
| Docs under a path on the same domain | 11 |
| Install or download repeated in a closing call to action | 8 |
| JSON-LD of any type | 8 |
| Install command in the hero | 4 (atuin, workmux, mise, bun); 6 show a download button instead |
| Hero media | screenshot 3, HTML mockup 3, chart 2, video 1, animation 1, logo or none 4, **GIF 0** |
| Explicit comparison on the page | 4 (uv, bun, cmux's FAQ, atuin's `/atuin-vs-fzf/`); separate compare pages: zed, cmux, atuin |
| Social proof | stars 5, quotes 6, logos 1, none 5 (mise, starship, uv, ghostty, zed) |
| FAQ on the page | 2 (herdr with 7 questions; cmux with 17, marked up as `FAQPage`) |
| `llms.txt` linked | 1 (workmux) |

The closest in size is workmux (3.1K stars). It shows a live star badge, one GitHub testimonial under the hero, three videos by other people and five community posts. herdr shows counts of what its users made instead of stars.

## 3. What the page carries

No primary source sets the copy of a landing page, so this section is the survey's patterns plus what Google's docs say about titles, snippets and images.

| Element | Evidence |
|---|---|
| One-line definition as `<h1>` / subline | All 14 open with one; the READMEs do too (`readme-survey.md` §2.1). README.md's "A local control room for coding agents that explains what your prompts changed." already fits |
| Install above the fold, with a copy button | 4 of 14 put the command in the hero; CLI-only tools (not GUI apps) mostly do |
| A still image, not a GIF | 0 of 14 use a GIF. `docs/studio/assets/readme/hero.png` exists |
| `<title>` with the brand at the start or end; a meta description | Google: titles "unique", "concise", brand at the start or end. Google may build the title from the `<h1>` or `og:title` instead. Snippets come mostly from page text ([title links](https://developers.google.com/search/docs/appearance/title-link), [snippets](https://developers.google.com/search/docs/appearance/snippet)) |
| Self-referencing `rel=canonical` | "strong" signal, absolute URL recommended ([canonical](https://developers.google.com/search/docs/crawling-indexing/consolidate-duplicate-urls)) |
| Open Graph image | ogp.me requires `og:title`, `og:type`, `og:image`, `og:url` ([ogp.me](https://ogp.me/)). Sizes: Meta at least 1200×630 (1.91:1); LinkedIn 1200×627; GitHub's repo social preview 1280×640, under 1 MB (sources in `search-indexing.md` §5; X's docs could not be fetched) |
| FAQ, "vs" lines, social proof | Rare (§2). For a 1-star project, the pattern for small sites is no social proof (5 of 14) rather than a star count |
| A line telling it apart from PartKeepr | No official source says it helps against a spelling correction (§4). It would only help a person who landed on the wrong result. Inference |

## 4. Getting into Google

| Question | What Google says |
|---|---|
| Must a new site do anything? | Usually not: "It can take a few weeks for Google to notice a new site" ([get on Google](https://developers.google.com/search/docs/fundamentals/get-on-google)) |
| How long after asking? | "Crawling can take anywhere from a few days to a few weeks", with no guarantee "instantly or even at all", and a quota ([ask Google to recrawl](https://developers.google.com/search/docs/crawling-indexing/ask-google-to-recrawl)). URL Inspection has a "Request indexing" button with a daily limit ([help](https://support.google.com/webmasters/answer/9012289)) |
| Verification | A Domain property needs a DNS TXT record. On github.io, which is on the Public Suffix List and has no DNS for Daniel, only a URL-prefix property works, verified by an HTML file or a meta tag ([verification](https://support.google.com/webmasters/answer/9008080), [properties](https://support.google.com/webmasters/answer/34592)) |
| Sitemap | "might not need" one under about 500 pages, though it helps new sites with few links. XML, RSS or text. Submit in Search Console or with a `Sitemap:` line in robots.txt. Google ignores `priority` and `changefreq`. The ping endpoint is gone ([overview](https://developers.google.com/search/docs/crawling-indexing/sitemaps/overview), [2023 deprecation](https://developers.google.com/search/blog/2023/06/sitemaps-lastmod-ping)) |
| Site name in results | `WebSite` markup on the home page of "the domain or subdomain"; "Google Search does not support site names at the subdirectory level", so `https://example.com/news` is "Not supported" ([site names](https://developers.google.com/search/docs/appearance/site-names), checked on the raw page) |
| "Did you mean" for a rare name | The ranking-systems guide has no spelling entry ([guide](https://developers.google.com/search/docs/appearance/ranking-systems-guide)). Search Help: the spell checker "uses the most common spelling of a given word, regardless of how you spell it" ([help](https://support.google.com/websearch/answer/134479)). Google's 2021 post: it auto-corrects only when "very confident" and always offers the original ([blog](https://blog.google/products/search/abcs-spelling-google-search/)). **Nothing official tells a site owner how to stop a correction.** Staff social, through a secondary report: Mueller said "brands can become stronger than the original meaning of a word" |

## 5. AI answer engines: whose index

| Engine | Index, from the vendor's own pages | Strength |
|---|---|---|
| Google AI Overviews / AI Mode / Gemini in Search | Google's index: "There are no additional requirements to appear in AI Overviews or AI Mode, nor other special optimizations necessary" ([AI features](https://developers.google.com/search/docs/appearance/ai-features)). Inclusion is a Search Console setting, on by default ([help](https://support.google.com/webmasters/answer/16908024)). Google-Extended covers Gemini training and grounding, not Search | Strong |
| Microsoft Copilot | "the Bing search service" ([Microsoft Learn](https://learn.microsoft.com/en-us/copilot/plan/manage-public-web-access)) | Strong |
| ChatGPT search | OAI-SearchBot decides inclusion ([bots](https://developers.openai.com/api/docs/bots)). The consumer product uses "third-party search providers", with Bing named only for Enterprise and Edu ([help](https://help.openai.com/en/articles/10093903)). "ChatGPT uses Bing" for consumer search is secondary | Moderate |
| Perplexity | Its own PerplexityBot; no outside index named ([docs](https://docs.perplexity.ai/guides/bots)) | Strong for the bot, silent on the rest |
| Claude web search | The tool docs name no provider ([docs](https://platform.claude.com/docs/en/agents-and-tools/tool-use/web-search-tool)). The subprocessor list has "Brave Search" for "Web Search" in "All products", plus TurboPuffer and Parallel Web Systems ([trust.anthropic.com](https://trust.anthropic.com/subprocessors)). Brave's pages don't name Anthropic | Moderate: Brave is the likely route; the mix is not public |
| `llms.txt` | Proposed by Jeremy Howard on 2024-09-03 for use at inference time ([llmstxt.org](https://llmstxt.org/)). Google: you can ignore "LLMS.txt files and other 'special' markup … Google Search itself doesn't use them". Making one "will neither harm nor help" ([AI optimization guide](https://developers.google.com/search/docs/fundamentals/ai-optimization-guide), checked on the raw page). No OpenAI or Anthropic doc says their search reads one | Strong for Google; nothing official for the others |

## 6. Bing, IndexNow and Brave

| Engine | Path for a site owner | Source |
|---|---|---|
| Bing Webmaster Tools | Sign in with a Microsoft, Google or Facebook account. Verify by XML file, meta tag, DNS TXT, Domain Connect, or **import from Google Search Console**: the import brings the sites and sitemaps, verifies them and re-syncs | [Bing 2025](https://blogs.bing.com/webmaster/2025/6/Start-Using-Bing-Webmaster-Tools-to-Improve-Your-Site-Visibility/), [import 2019](https://blogs.bing.com/webmaster/2019/9/Import-sites-from-Search-Console-to-Bing-Webmaster-Tools/) |
| IndexNow | A key of 8 to 128 characters in `{key}.txt` at the root, or elsewhere with `keyLocation`. GET `/indexnow?url=…&key=…` or a JSON POST of up to 10,000 URLs, shared with every participating engine. Participants: Bing, Yandex, Seznam, Naver, Yep, Internet Archive, Amazonbot. **Not Google.** It doesn't replace a sitemap. On a static site: commit the key file, then POST to `api.indexnow.org` from CI after the deploy | [documentation](https://www.indexnow.org/documentation), [searchengines.json](https://www.indexnow.org/searchengines.json), [FAQ](https://www.indexnow.org/faq) |
| Brave | No console. "You can submit your page for re-fetching" at [search.brave.com/submit-url](https://search.brave.com/submit-url); that it takes new sites is only in forum posts. No distinct user agent: Brave won't crawl what Googlebot can't. Discovery is partly from the opt-in Web Discovery Project. Results come from Brave's own index, which its Search API also serves | [crawler help](https://search.brave.com/help/brave-search-crawler), [independence](https://brave.com/blog/search-independence/), [API](https://brave.com/search/api/) |

## 7. Structured data

| Markup | What it gets | Source |
|---|---|---|
| `SoftwareApplication` | Google's rich result **requires** `name`, `offers.price` (0 if free), and one of `aggregateRating` or `review`. `applicationCategory` (`DeveloperApplication`) and `operatingSystem` are recommended. A free tool with no real ratings or reviews does not qualify. The markup is still valid schema.org | [Google](https://developers.google.com/search/docs/appearance/structured-data/software-app) (checked on the raw page), [schema.org](https://schema.org/SoftwareApplication) |
| `WebSite` (site name) | `name` and `url`, optionally `alternateName`, on a domain or subdomain home page only | [site names](https://developers.google.com/search/docs/appearance/site-names) |
| `Organization` | No required properties; `logo` (at least 112×112), `url`, `sameAs` recommended | [Google](https://developers.google.com/search/docs/appearance/structured-data/organization) |
| Any | "it does not guarantee that it will be present" | [policies](https://developers.google.com/search/docs/appearance/structured-data/sd-policies) |

## 8. Domain and hosting

**Availability and price (checked 2026-11-29, about 12:38 UTC):**

| Domain | Status | Porkbun (reg / renew per year) | Cloudflare (secondary list) |
|---|---|---|---|
| plotkeeper.dev | unregistered (Google Registry RDAP 404) | $12.87 ($8.75 first-year sale) / $12.87 | $8.20 / $12.20 |
| plotkeeper.app | unregistered | $14.93 ($8.75 sale) / $14.93 | $8.20 / $14.20 |
| plotkeeper.sh | unregistered (`whois.nic.sh`: "Domain not found.") | $46.65 ($31.20 sale) / $46.65 | $45.00 |
| plotkeeper.com | taken, aftermarket for sale | (list $11.81) | (list $10.46) |
| plotkeeper.io | taken, live cemetery product | — | — |

Porkbun prices are from [porkbun.com/products/domains](https://porkbun.com/products/domains). Cloudflare's own page says only that it does "not mark up domain prices at all" ([registrar](https://www.cloudflare.com/products/registrar/)). The per-TLD figures come from NameBeta's cfdomainpricing.com (secondary). Cloudflare Registrar requires Cloudflare's nameservers ([FAQ](https://developers.cloudflare.com/registrar/faq/)). "Unregistered" means not found in RDAP or WHOIS, not that the registrar would price it as non-premium.

**`.dev`** "is included on the HSTS preload list, making HTTPS required on all connections" ([registry.google](https://www.registry.google/domains/dev/)). GitHub Pages' Enforce HTTPS meets that, though it can take up to 24 hours to become available.

**GitHub Pages:**

| Fact | Source |
|---|---|
| Project site at `danielrispler.github.io/plotkeeper/`. Pages is not enabled today (`gh api …/pages` 404), and there is no user site | command, 2026-11-29 |
| Publish from a branch (root or `/docs`) or from an Actions workflow; GitHub recommends Actions for non-Jekyll builds | GitHub Pages docs (`search-indexing.md` §6) |
| Limits: site at most 1 GB, soft 100 GB/month bandwidth, 10-minute deploys; not for sites mainly about commercial transactions or SaaS | same |
| Apex: A records `185.199.108.153` to `.111.153`, AAAA `2606:50c0:8000::153` to `8003::153`. `www`: a CNAME to `danielrispler.github.io`. GitHub recommends `www`, no wildcard records, and verifying the domain (TXT `_github-pages-challenge-danielrispler`) against takeover | same |

**github.io subpath compared with an own domain, per Google:**

| Loses on a subpath | Source |
|---|---|
| A site name in results | [site names](https://developers.google.com/search/docs/appearance/site-names) |
| Its own `robots.txt`, which crawlers read only at the host root, so it would need a `danielrispler.github.io` repo | [robots.txt](https://developers.google.com/search/docs/crawling-indexing/robots/robots_txt) |
| Change of Address on a later move: "cannot move properties at the path level". A move relies on 301s. GitHub does serve path-keeping 301s from a project's github.io URL to its custom domain (seen with `jekyll.github.io/jekyll/…` to `jekyllrb.com/…`), but GitHub's docs don't say so | [help](https://support.google.com/webmasters/answer/9370220); command |
| A Domain property in Search Console (URL-prefix only) | §4 |

No official Google page ranks github.io lower. The SEO starter guide says keywords in the domain barely matter. Staff social, through a secondary report (January 2026): Mueller said "A free subdomain hosting service attracts a lot of spam & low-effort content" and advised an own domain, without naming github.io.

## 9. Where the site's code lives

| Project | Code | Deploy |
|---|---|---|
| aider | same repo, `aider/website/` (Jekyll), `CNAME` | GitHub Pages via Actions (`.github/workflows/pages.yml`) |
| workmux | same repo, `docs/` (Astro), `docs/public/CNAME` | GitHub Pages via Actions, also on a daily cron (`docs.yml`) |
| starship | same repo, `docs/` (VitePress) | Netlify through Actions (`publish-docs.yml`) |
| mise | same repo, `docs/` (VitePress) | Actions to Cloudflare (inferred from `docs-impl.yml`) |
| uv | same repo, `docs/` (MkDocs) | Actions opens a PR into the separate `astral-sh/docs` repo |
| T3 Code | same monorepo, `apps/marketing/` (Astro) | Vercel (`vercel.ts`) |
| cmux | same monorepo, `web/` (Next.js) | Vercel (`web/vercel.json`) |
| Ghostty | separate `ghostty-org/website` | Vercel Git integration (inferred) |
| atuin docs | separate `atuinsh/docs` | GitHub Pages via Actions |
| herdr | private site repo, fed by the public repo's `docs/` | Cloudflare Pages deploy hook (`website-deploy.yml`) |

Seven of 10 keep the site in the same repo. Of GitHub Pages' sources, branch publishing of `/docs` would publish this repo's whole `docs/` tree (`docs/studio/…`), so a `site/` folder fits only an Actions deploy (inference from the Pages publishing options). A new folder in this repo also means a `system-map.json` change in the same PR (AGENTS.md, "The system map").

## 10. Options for the grilling

Daniel's choices. Each option comes with its evidence.

**A. The name and the domain**

| Option | For | Against |
|---|---|---|
| A1. Buy `plotkeeper.dev` now | Unregistered; about $13 a year (Porkbun) or $8.20 for the first year (Cloudflare, secondary list). Gets a site name, its own robots.txt, a Domain property and no later move (§8). 3 of 14 surveyed tools use .dev | HTTPS is required (fine on Pages). Doesn't fix the shared name (§1) |
| A2. `.sh` or `.app` | `.sh` signals a CLI (atuin, astral); `.app` costs like `.dev` | `.sh` costs about $46 a year. `.app` reads as a GUI app |
| A3. github.io now, a domain later | $0; Pages works today | No site name, no robots.txt, and no Change of Address on the move (301s only). 0 of 14 surveyed use github.io |
| A4. Settle the name before any domain | plotkeeper.io is a live "PlotKeeper" product, plotkeeper.com is for sale, and a "PlotKeeper" VS Code extension already pitches "understand AI-generated … codebases". The npm package is 5 days old | Brave already lists Daniel's repo for the name. A rename costs the npm name, the docs and the links |

**B. Contents (beyond the hero sentence, `npx plotkeeper` and `hero.png`)**

| Option | For | Against |
|---|---|---|
| B1. One page: hero, install, image, 5 benefits (README's "What you get"), the agents table, privacy, links to the GitHub docs | Matches the common pattern; reuses the README | Docs stay on GitHub, so the site's pages hold few words |
| B2. B1 plus an FAQ in the words people ask an AI, and one "vs" line (herdr and T3 Code, as the README's "Why" already says) | The README already has a "vs" line. FAQs and comparisons are how atuin, cmux and bun answer "X vs Y" | Rare (FAQ on 2 of 14). No source says an FAQ helps AI answers. Google says AI features need "no … special optimizations" |
| B3. A docs site built from `docs/studio/behaviour/` | 11 of 14 have docs under a path on the site's own domain. More indexed pages | A build step and a generator; more upkeep for a solo project |
| Per item | `SoftwareApplication` JSON-LD: valid but no rich result without reviews. `WebSite` site name: needs an own domain. `llms.txt`: Google ignores it, no engine confirmed reading it. A PartKeepr line: no official effect. OG image 1200×630 plus the GitHub social preview 1280×640: on 12 of 14 sites | |

**C. Where the code lives**

| Option | For | Against |
|---|---|---|
| C1. `site/` in this repo, deployed by an Actions workflow | 7 of 10 surveyed; one PR changes the README and the site together | Adds a folder to the system map and a workflow; `npm run check` and snap don't cover it unless told to |
| C2. A separate repo (`danielrispler/plotkeeper-site`) | Keeps the product repo and its checks clean; Ghostty and atuin's docs do this | Copy drifts from the README, and two repos to keep up |
| C3. `docs/` branch publishing | No workflow | Publishes all of `docs/studio/`, the research notes included |

**D. Which engines, and when**

| Option | For | Against |
|---|---|---|
| D1. Search Console only | Google is the one that corrects the name; "Request indexing" and a sitemap there | Doesn't touch Bing, so not Copilot |
| D2. Search Console, then Bing Webmaster Tools by import, plus IndexNow in the deploy | One import verifies Bing. IndexNow reaches Bing, Yandex and others from CI. Copilot uses Bing | Another account; IndexNow does nothing for Google |
| D3. D2 plus Brave's submit-URL form | Brave is on Anthropic's web-search subprocessor list | Brave already lists the repo; no console; the form's effect on new sites is only reported in forums |
| D4. Register nothing; let crawlers find it from the GitHub homepage field and the npm page | Google says a new site usually needs nothing; Brave found the repo unaided | "A few weeks" to be noticed, with no view of what was indexed |

**E. Timing**

| Option | For | Against |
|---|---|---|
| E1. Now, before the launch (#875) | Indexing takes days to weeks (§4), so the site exists when Show HN links arrive | The name question (A4) is open |
| E2. With the launch | One push; inbound links arrive together | The first visitors from the launch meet a site not indexed yet |
| E3. Wait: keep GitHub and npm as the only pages | $0, no upkeep; set the repo's homepage field when a site exists | Google keeps showing PartKeepr; no site name |
