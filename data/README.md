# Hunter data (`eleons.json`)

The Hunter's search list comes from a local file, `eleons.json`, inside the
app data folder:

- Windows: `%APPDATA%\com.eleonhunter.app\eleons.json`
- Sprites: same folder, for example `%APPDATA%\com.eleonhunter.app\sprites\puppetear.png`

Press **Open data folder** in the sidebar to get there. On first start the app
copies a small starter file there. Edit it, restart the app (or reopen the
Hunter page) and the new entries show up.

## Why is the list not full?

The data is **not** scraped from eleonadventure.com. That site asks people not
to copy its tables or data collection into other apps
(<https://eleonadventure.com/terms.txt>). Its own advice is to collect data
from the game. So the Hunter ships with a tiny starter set (a short quote from
the site, with a link) and you fill in the rest yourself, from the game or
with the wiki's written permission.

The Wiki tab itself is fine: it loads the live eleonadventure.com page in the
app window, and its **Hunt with Eleon Hunter** button works for any Eleon that
the page shows as catchable, even when that Eleon is not in `eleons.json`.

## File format

```json
{
  "note": "Any text for yourself.",
  "source": "Where your data comes from.",
  "eleons": [
    {
      "name": "Puppetear",
      "number": 138,
      "types": ["dark"],
      "rarity": "Mythical",
      "catchable": true,
      "location": "Hollow Overgrown (secret quest, then under 0.1% in the grass)",
      "sprite": "sprites/puppetear.png"
    }
  ]
}
```

| Field       | Required | Notes |
|-------------|----------|-------|
| `name`      | yes      | Exact in-game name. Spaces, `-` and `'` are allowed. |
| `number`    | no       | Pedia number, shown as `#138`. |
| `types`     | no       | Zero or more of: `basic`, `flora`, `water`, `electric`, `fire`, `earth`, `dark`, `frost`, `air`, `martial`, `bug`, `psychic`, `metal`, `soul`, `fairy`, `mystic`, `toxic`. |
| `rarity`    | no       | Free text. `Mythical` and `Legendary` are used for the empty-search suggestions. |
| `catchable` | yes      | `true` only if you can meet it in the wild. Only catchable Eleons can be selected for hunting. |
| `location`  | no       | Where it can be found. |
| `sprite`    | no       | One of: a `https://` link to an image (the starter file links `https://eleonadventure.com/images/eleons/<name-lowercase>.webp`), a path relative to the data folder (PNG, WebP, JPEG or GIF), or a `data:image/...` URL. Leave empty for a letter tile. |

Entries with `catchable: false` still show up in search (dimmed, marked
"Not catchable") so you can see the difference, but they cannot be hunted.

## Sprites

The starter file does not contain any sprite files. Each entry links to the
image on eleonadventure.com (for example
`https://eleonadventure.com/images/eleons/puppetear.webp`), and the app loads
it live, the same way a browser does. If the link does not load (offline, or
the file was renamed), the card shows a letter tile instead.

To add another Eleon, open its pedia page on the wiki and use the image link
shown there (`/images/eleons/<slug>.webp`) as the `sprite` value, with
`https://eleonadventure.com` in front. You can also point `sprite` at your
own image file in this folder instead. Eleons artwork belongs to Eleon Co.
