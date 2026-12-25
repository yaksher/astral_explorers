# Decorative storage-shell and fitting catalogue artwork

Original fictional display sculptures, not accurate hardware models. Art uses
only record names and broad civilian visual motifs, with intentionally invented
proportions, color bands and neutral blank ends. No real engineering dimensions,
specific mechanical systems, interior surfaces or functional construction are
represented. No runtime, manifest, simulation, selection or attachment changes.

- AEM1, one material/map ID 1, 512×512 opaque RGBA8, little endian.
- Y-up normalized art boxes: x/z radial extent ≤0.5, y in [0,1]; short
  forms intentionally do not fill unit height. Fit the actual bounds if
  displaying them in a detached artwork preview, not in selection/physics.
- Smooth analytic profile normals and independent flat decorative end normals,
  48 radial segments, duplicated periodic UV seams. Clear restrained ivory,
  graphite, brushed silver, ochre and copper palette. No photos, textures or
  marks borrowed from third parties. No functional interfaces. This group does
  not declare flush-seam metadata because the fictional proportions are
  independent aesthetic choices, not matching attachment interfaces.
- SIC (`18-sic`) and SIVB (`19-sivb`) should reuse `../SIC` and `../SIVB` from
  the previously approved stock artwork at the combined art base; only this
  lookup note, no duplicate binary or physical catalogue mapping.
- `25-dragon`, `25-ida2`, `37-surveyor`, `38-eagle` are in a separate group.

## Reproduction

`python3 content/art/catalogue/shells_generate.py --batch N` for N=1 through 5.
Use Python 3 with NumPy and Pillow (authored/tested at NumPy 2.3.5, Pillow
13.0.0). Add `--verify` to regenerate bytes in memory and check the AEM,
texture and neutral contact sheet exactly; also validates finite unit normals,
triangle winding, material/index bounds, UV seams, closed blank caps and
opaque image size. PNG outputs are offline static orthographic art previews
of the exact AEM bytes, not game captures. No live runtime activation asserted.

## Coverage and generation receipts

The table lists the SHA-256 of each one-model/one-map asset. Separate numbered
contact sheets contain all items in their generation batch.

| Batch | ID | Vertices | Triangles | AEM SHA-256 | RGBA SHA-256 |
|---:|---|---:|---:|---|---|
| 1 | `18-electron` | 1470 | 2688 | `ca35a24e2df9905dc2107dc422b9f2c9b2e016bda4ba63bb327b2fee8decfcf2` | `4ef9b8a785ac8bd36cf3c886023c4b6eec72a0d3085b47fd65a37c9d3d7d324a` |
| 1 | `18-electron-upper` | 1470 | 2688 | `8386edaf02face350726598386455332aa7502555b6c4942565562331e3c48b3` | `d465f7af82156b89a83062cfb598346db048d163368df337ddca18a4fe2a0550` |
| 1 | `18-falcon` | 1470 | 2688 | `4d6726dff014923f3d80139b20f7ee8f23b54bfa0410533d6af7be7c015efa0e` | `1e4d19fd4ce722023bac7de331ffc684444f733bb969b61623802aea3d2d2aad` |
| 1 | `18-falcon-upper` | 1470 | 2688 | `a22fb68e93a73bab0c93755d5c43dd7032ef0020e7a7fca0aa6463582ed1a08f` | `88a9db4be6cb14d9330152dcfcfda732422ea13f4534bd3882f12fbb68a22dae` |
| 1 | `19-sii` | 1421 | 2592 | `e28c232fece0c19a8ee8fa11b2bb33cb362c32ca386e264f0e65047ea0796e1e` | `ca1d9ba4221d53566ed53ffff69f40a098daab0d34f09604122e0c5a96afc739` |
| 1 | `19-centaur` | 1470 | 2688 | `c96a50cebbe4070bcb2af4d105833a85d02860acccd2c822341a0851651a3540` | `148caa3ce51eea828df00f1d7c8593e8f6484e5fce76a2c5c1772e828b3c92fc` |
| 2 | `18-game-small` | 1421 | 2592 | `73fb8b87ae5e7f4f4e322a6552befb7e7833ff9ce0119931a443da2d05a3a1fa` | `a63e8a8bbd78081d90243b2a9194535fd157d7f74dff4beaf8fbca29cb43d0c9` |
| 2 | `18-game-medium` | 1421 | 2592 | `932be913b23c2789f1ac12e9b0e8e48e12be25bfb9a152c88afb6b276515bb72` | `646a5519976de1b32858f1b164c2e05dc321f795d5e5e6fb8734737982c9b262` |
| 2 | `19-game-medium` | 1421 | 2592 | `f7b177e1836658ac88eafa5f52b6d72c0b7b200b8a7bdb76edc8d2e1eba7c9d5` | `2602a250197f7149965f577a5703075b518e4e3e4dfa1459eec2105f0236459d` |
| 2 | `20-gr1` | 1519 | 2784 | `c6618e5fa21c4b53a9863d185d46197cb424e03ef235b1e3609ad8ff36e9158f` | `490fa123a52829ba2233023d518e8c885788365de91114d8b9fe80b0176decab` |
| 2 | `20-rcs` | 1519 | 2784 | `5410f66a7b9b8f3f4d9e3d0f024e6fb5bc65d9d67340ad0c358226e203fc82f0` | `1106db55ab1f43869ec493a1fdc92b2e5894f68ad8db234063ba1eeed53c40d5` |
| 3 | `20-surveyor` | 1421 | 2592 | `86c17962eaf21e1a7305da3107575b33cd45a46337757506ae26f64400273446` | `a10c15d1a121b253ffb16af18f0419be2f714f18046d71458e0a1135c12473e3` |
| 3 | `20-mars` | 1519 | 2784 | `323419a33c3949c57e5810d58f78a0849c29ec7202826740170eb0553f838331` | `6c895581a25f62af3419b876e411e94ded19c7afc37115ebed8709c732ce7837` |
| 3 | `20-lm-ascent` | 1421 | 2592 | `de22300b390c821469475b79531d25259323d99e747197d7fe2128b3d4978b06` | `a418ad2ee7804dd9ff27e38e5afc1448511be8f6fd144348eaecf604fa44f427` |
| 3 | `20-lm-descent` | 1470 | 2688 | `406440d7a9199c9c2ba4ed1232ae921765317fcf1fedb3e0172defd9fa7a9517` | `be67ea47064006cbba6540b7edb0d0c10f8e22d1f6ac56765dd1c82d87d1c9af` |
| 3 | `20-service` | 1421 | 2592 | `964352781b37424b98af965f97c33f797bb3db37171e10ef85d4f6281b18d87d` | `679df4965f20006dee372900084b6a5cb997cedff5a4fd0c499c11c298e78e5f` |
| 4 | `21-lvsa` | 1470 | 2688 | `3d9399cedba9f7824eefed1061f735748ea5670c3eede3ae83106eaad31d3775` | `7bb0c9d98407d4dd4998b56cbfce8fb1cb66d6f07bfa12e21e3aac12382bad22` |
| 4 | `21-strut` | 1519 | 2784 | `34a7fe12848489658bdc8e752219b2d240b3c476624182c05b058dc02002ccc0` | `193bcb635dd492ab68c5635c6d83b3974247798ed7929ba3f29b6f74e684d01d` |
| 4 | `22-lightband` | 1519 | 2784 | `e6764676ab01bebb80e1a83dace0402695731bd9e7bbb24d4ebeaed22970fea8` | `c86e44f72858ae51018288939bcfbb10d8776282e39e9662ccd299d30e3d704b` |
| 4 | `22-falcon` | 1421 | 2592 | `49769db609f16ac9d41af5fe1f31ffc0d6e306b2afc51d3a9e9e933eff5c2b79` | `3fbbe4506d16a61a8c43b93f88cd16ffb2e4f28afe435323be54818cf570f806` |
| 4 | `23-shuttle` | 1421 | 2592 | `da895832880ead25c1c8d79b46c6bb0558f66d4b813ef7b7cd944a5a503e2786` | `2d6a0449cd103a665dd4064b7d5008d08ce4fb3d3db4ef62685514222fd1157d` |
| 5 | `24-atlas-lpf` | 1568 | 2880 | `40f903c32f209301a28086666f9be7100df3a722f4b34d5f1764ca34830059ee` | `80450e47f0a47ff86a55d0841777f68c94c9bfebae7c7ab857d019f095f54414` |
| 5 | `22-electron` | 1421 | 2592 | `7148be210ec4844905c7cc60cd713360fa8dbbd3f9a077eda0ea75de52cd785c` | `69d8932dca5b06b2ee1733c93766837e0a779a24fd102cfb44354d72898a1b36` |
| 5 | `22-sic` | 1519 | 2784 | `a9dcf80d9988bcadfc5620323c5a58aa52d73be052f586a5b454c595d586fdc6` | `26d7918c58a9b5585c763af3ad201552c4d72ff0baeb4176cefb9ee2702b1cdf` |
| 5 | `22-sii` | 1470 | 2688 | `0f0b81ba60efe685e259252314c249eaeb814cf39aec9e23cae7d78371b2c6ef` | `d367af4c61fb475abe05dc0bc56612e1476bdf8a9583b1871ba003505769a875` |
| 5 | `24-electron` | 1470 | 2688 | `7d958b9908a2d52f6982ef55ea73def59e831dd82041157d4cb9254283e979dd` | `bbad92e0f2a23312271129b41c4740e7dff2a89044c367d52baa357794901aab` |

Final verification: exact 26 assigned IDs (16 new storage-shell records and
10 visual fitting records), no omissions or extras; 26 distinct AEM hashes
and 26 distinct RGBA hashes. Total 38,122 vertices and 69,696 triangles
(1,421–1,568 vertices / 2,592–2,880 triangles per artwork), 29,472,240
raw AEM+RGBA bytes. All five `--verify` commands passed with the final
source, including byte-identical 1020×832 contact sheets; all were visually
inspected. Neutral artwork, no in-game rendering test or activation.

| Contact sheet | SHA-256 |
|---|---|
| [shells-contact-1.png](shells-contact-1.png) | `6a82cd9cad6a364d63ff0312836ba5426dbe0e4730c80abccad3b2fee0b5a232` |
| [shells-contact-2.png](shells-contact-2.png) | `7e10eb1a4143fe3a71b95930d5671326e4f599e714303cfc8c43df056e1ba54c` |
| [shells-contact-3.png](shells-contact-3.png) | `bb18d28d03691ece9648ab8ea7b2442f759a44dba23d824e1d166f87d71b33d8` |
| [shells-contact-4.png](shells-contact-4.png) | `813c8b34ead7156e31b4c451946b5713fd7521d47a37a7dad4c38981eb2fd508` |
| [shells-contact-5.png](shells-contact-5.png) | `5cb3ed0c7f3635b5de6b4bd8f85ddafe789d5662c10a69d57d878792c93b5f73` |
