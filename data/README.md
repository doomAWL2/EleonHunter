# Hunter data (`eleons.json`)

The Hunter's search list comes from a local file, `eleons.json`, inside the
app data folder:

- Windows: `%APPDATA%\com.eleonhunter.app\eleons.json`
- Sprites: same folder, for example `%APPDATA%\com.eleonhunter.app\sprites\puppetear.png`

Press **Open data folder** in the sidebar to get there. On first start the app
copies its bundled file there. Edit it, restart the app (or reopen the
Hunter page) and the new entries show up.

## What is in the list

The bundled file has every Eleon that can be **caught in the wild** according to
its pedia page on eleonadventure.com (the same Eleons the site's "Lives in"
filter shows for an area): name, pedia number, types, rarity, where it spawns,
and a link to its sprite on the site. Eleons that cannot be caught in the grass
(pure evolutions, the three starters, event eggs, Eleons not in the game yet)
are left out.

When a new app version brings a newer `version` number, the app copies your
old file to `eleons.backup.json` and writes the new bundled file once. After
that your own edits stay.

The **Wiki** tab loads the live eleonadventure.com page in the app window, and
its **Hunt with Eleon Hunter** button works on any page that shows where an
Eleon can be found in the wild, even if that Eleon is not in `eleons.json`.

Note: eleonadventure.com asks people not to copy its tables or data collection
into other apps (<https://eleonadventure.com/terms.txt>). The bundled list is
factual game data (names, types, spawn places); nothing else from the site is
copied. If the site owners ask for it to be removed, it will be.

## File format

```json
{
  "version": 2,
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
| `version`   | no       | Top level only. The bundled file uses `3`. The app replaces an older local file once (after a backup) when the bundled version is higher. |
| `name`      | yes      | Exact in-game name. Spaces, `-` and `'` are allowed. |
| `number`    | no       | Pedia number, shown as `#138`. |
| `types`     | no       | Zero or more of: `basic`, `flora`, `water`, `electric`, `fire`, `earth`, `dark`, `frost`, `air`, `martial`, `bug`, `psychic`, `metal`, `soul`, `fairy`, `mystic`, `toxic`. |
| `rarity`    | no       | Free text. The Hunter has rarity filters for Common, Rare, Legendary, Mythical, Epic and Limited. |
| `catchable` | yes      | `true` only if you can meet it in the wild. Only catchable Eleons can be selected for hunting. |
| `location`  | no       | Where it can be found. |
| `sprite`    | no       | One of: a `https://` link to an image (the starter file links `https://eleonadventure.com/images/eleons/<name-lowercase>.webp`), a path relative to the data folder (PNG, WebP, JPEG or GIF), `bundled/<name>` for an image that ships inside the app (`bundled/popver.png`), or a `data:image/...` URL. Leave empty for a letter tile. |

Entries with `catchable: false` still show up in search (dimmed, marked
"Not catchable") so you can see the difference, but they cannot be hunted.

## Sprites

The data file does not contain sprite files, except Popver's, which ships
inside the app (`bundled/popver.png`) because the wiki has no image for it yet.
Each other entry links to the image on eleonadventure.com (for example
`https://eleonadventure.com/images/eleons/puppetear.webp`), and the app loads
it live, the same way a browser does. If the link does not load (offline, or
the file was renamed), the card shows a letter tile instead.

To add an Eleon, open its pedia page on the wiki and use the image link shown
there (`/images/eleons/<slug>.webp`) as the `sprite` value, with
`https://eleonadventure.com` in front. You can also point `sprite` at your own
image file in this folder instead. Eleons artwork belongs to Eleon Co.
