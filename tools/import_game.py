#!/usr/bin/env python3
"""Take what the tracker needs from an installed copy of Silksong.

    python3 tools/import_game.py "path/to/Hollow Knight Silksong"

Four things come out of the game's own records of fish ("Reelbug" assets) and tools:

  * `item` in data/fish.toml - the name of the fish's inventory item ("Reelbug Gold Spindle"
    for the fish whose code name is "Spindle Gold"). It is the key the save file and the
    game's memory hold catches under, and it is not always "Reelbug " + the code name.
  * `reel` in data/fish.toml - the name of the animation the fish plays while it is reeled in
    ("Spindle Gold Reel"). A fish out of the water still carries it, which is how memory
    tells which fish that is.
  * assets/icons/<code name>.png - the fish's picture from the catch board, trimmed to the
    drawing so it fills a square cell.
  * assets/app-icon.png and .ico - the Linecaster, the fishing tool, from the inventory.

data/fish.toml must already exist (tools/import_sheet.py writes it); only its `item` and
`reel` lines are touched. Nothing else from the game is written anywhere.

Requires UnityPy, TypeTreeGeneratorAPI and Pillow.
"""
import re
import sys
import warnings
from pathlib import Path

import UnityPy
import UnityPy.config
from PIL import Image
from UnityPy.helpers.TypeTreeGenerator import TypeTreeGenerator

ROOT = Path(__file__).resolve().parent.parent
FISH_TOML = ROOT / "data" / "fish.toml"
ICONS = ROOT / "assets" / "icons"
APP_ICON = ROOT / "assets" / "app-icon.png"
# Transparent pixels kept around the drawing.
MARGIN = 2


def one(base: Path, pattern: str) -> Path:
    found = sorted(base.glob(pattern))
    if len(found) != 1:
        sys.exit(f"expected one {pattern} under {base}, found {len(found)}")
    return found[0]


def app_icon(assets: Path, bundles: Path, types: TypeTreeGenerator) -> None:
    tools = UnityPy.load(str(assets / "tools" / "toolitems.bundle"))
    tools.typetree_generator = types
    tool = next(
        (o for o in tools.objects if o.type.name == "MonoBehaviour" and o.peek_name() == "Linecaster"),
        None,
    )
    if tool is None:
        sys.exit("the game has no tool named Linecaster")
    wanted = tool.read_typetree()["states"][0]["InventorySprite"]["m_PathID"]
    atlases = bundles / "atlases_assets_assets" / "sprites" / "_atlases"
    atlas = UnityPy.load(str(atlases / "inventory_patch.spriteatlas.bundle"))
    sprite = next((o for o in atlas.objects if o.path_id == wanted), None)
    if sprite is None:
        sys.exit("the Linecaster's picture is not in the inventory_patch atlas")
    image = sprite.read().image.convert("RGBA")
    image = image.crop(image.getchannel("A").getbbox())
    side = max(image.size) + 2 * MARGIN
    square = Image.new("RGBA", (side, side))
    square.paste(image, ((side - image.width) // 2, (side - image.height) // 2))
    square.save(APP_ICON, optimize=True)
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    square.resize((256, 256), Image.LANCZOS).save(
        APP_ICON.with_suffix(".ico"), sizes=[(s, s) for s in sizes]
    )


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    data = one(Path(sys.argv[1]), "*_Data")
    bundles = one(data, "StreamingAssets/aa/Standalone*")
    assets = bundles / "dataassets_assets_assets" / "dataassets"

    warnings.simplefilter("ignore")
    version = UnityPy.load(str(data / "globalgamemanagers")).objects[0].assets_file.unity_version
    UnityPy.config.FALLBACK_UNITY_VERSION = version
    # The bundles are stripped of type information; it is rebuilt from the game's assemblies.
    types = TypeTreeGenerator(version)
    types.load_local_dll_folder(str(data / "Managed"))

    env = UnityPy.load(
        str(assets / "reelbugreferences.bundle"), str(assets / "collectables" / "reelbugs.bundle")
    )
    env.typetree_generator = types
    records = {}
    for obj in env.objects:
        if obj.type.name == "MonoBehaviour":
            records[obj.path_id] = obj.read_typetree()
    # A Reelbug has a board picture; its inventory item has a reward tier.
    reelbugs = {r["m_Name"]: r for r in records.values() if "hangingBoardSprite" in r}

    board = UnityPy.load(str(bundles / "reelbugboard_assets_all.bundle"))
    textures = {}
    for obj in board.objects:
        if obj.type.name == "Texture2D":
            tex = obj.read()
            textures[tex.m_Name] = tex

    text = FISH_TOML.read_text(encoding="utf-8")
    text = re.sub(r"^(item|reel) = .*\n", "", text, flags=re.M)
    ids = re.findall(r'^\[\[fish\]\]\nid = "(.*)"$', text, flags=re.M)
    items = {}
    reels = {}
    ICONS.mkdir(parents=True, exist_ok=True)
    for code in ids:
        reelbug = reelbugs.get(code)
        if reelbug is None:
            sys.exit(f"{code}: the game has no Reelbug of that name")
        item = records.get(reelbug["collectibleItem"]["m_PathID"])
        if item is None or "rewardTier" not in item or not reelbug["showInCollection"]:
            sys.exit(f"{code}: not a collectable fish in this version of the game")
        items[code] = item["m_Name"]
        reels[code] = reelbug["animationReel"]

        sprite = reelbug["hangingBoardSprite"]["m_SubObjectName"]
        if sprite not in textures:
            sys.exit(f"{code}: board picture {sprite!r} is missing")
        image = textures[sprite].image.convert("RGBA")
        left, top, right, bottom = image.getchannel("A").getbbox()
        image = image.crop(
            (
                max(left - MARGIN, 0),
                max(top - MARGIN, 0),
                min(right + MARGIN, image.width),
                min(bottom + MARGIN, image.height),
            )
        )
        image.save(ICONS / f"{code}.png", optimize=True)

    if len(set(items.values())) != len(items):
        sys.exit("two fish share an inventory item")
    if "" in reels.values() or len(set(reels.values())) != len(reels):
        sys.exit("a fish has no reel animation, or two fish share one")

    def with_item(match: re.Match) -> str:
        code = match.group(1)
        return f'{match.group(0)}\nitem = "{items[code]}"\nreel = "{reels[code]}"'

    text = re.sub(r'^\[\[fish\]\]\nid = "(.*)"$', with_item, text, flags=re.M)
    FISH_TOML.write_text(text, encoding="utf-8", newline="\n")
    app_icon(assets, bundles, types)
    print(f"Unity {version}: {len(items)} fish - item and reel names in {FISH_TOML}, pictures in {ICONS}, icon in {APP_ICON}")


if __name__ == "__main__":
    main()
