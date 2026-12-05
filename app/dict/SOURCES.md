# Dictionary

English (US and UK) for spellcheck, read by `src/spell.rs`. All of it comes from [SCOWL](http://wordlist.aspell.net) 2020.12.07, size 60, under its license (MIT- and BSD-style, with the WordNet 1.6 notice), shipped unchanged as `LICENSE`.

- en.aff.gz: [wooorm/dictionaries](https://github.com/wooorm/dictionaries) `dictionaries/en/index.aff` at commit `8cfea406b505e4d7df52d5a19bce525df98c54ab` (sha256 `8ae1f19d4840d957728ad90555d5a8dff6cc5c046279c95ff0c00fc0a0136c7b`; `en-GB/index.aff` is the same file), gzipped here.
- en.dic.gz: the same commit's `dictionaries/en/index.dic` (sha256 `f0b1a234bd178bdd01875b2a392a9647f888b8fe879f79c52aae62c2759b3647`) and the lines of `dictionaries/en-GB/index.dic` (sha256 `869fe17ba4ee4b5401c60a666ee2d6a3dcc237f460b7294435df1cc6a799aa57`) it does not hold, merged and gzipped here: 49,568 + 1,330 = 50,898 entries.
- common.txt.gz: `final/english-words.10`, `american-words.10` and `british-words.10` from `scowl-2020.12.07.tar.gz` (`https://downloads.sourceforge.net/wordlist/scowl-2020.12.07.tar.gz`, sha256 `5587667caa20c4891390c2d42dbb4d5c4c3f41bee77af1457ece3ba23fb859cc`), converted from Latin-1 to UTF-8, sorted and made unique here: 4,453 words.
- LICENSE: the same commit's `dictionaries/en/license`, unchanged.

Rebuilt byte for byte (GNU gzip 1.15) from the inputs above, with `en.aff`, `en.dic`, `gb.dic` and the tarball's `final/` in the current folder:

```sh
export LC_ALL=C
tail -n +2 en.dic > us.body
tail -n +2 gb.dic | grep -vxF -f us.body > gb.only
{ cat us.body gb.only | wc -l; cat us.body gb.only; } > merged.dic
cat final/english-words.10 final/american-words.10 final/british-words.10 | iconv -f latin1 -t utf-8 | sort -u > common.txt
gzip -9 -n -c en.aff > en.aff.gz
gzip -9 -n -c merged.dic > en.dic.gz
gzip -9 -n -c common.txt > common.txt.gz
```
