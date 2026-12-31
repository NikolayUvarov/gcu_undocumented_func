---
write: 2 paper=240x186 margins=14,20.3,14,20.3 ends=6
write-body: size=9pt below=5pt
write-title: size=18pt below=2pt
write-code: size=8pt
write-heading-1: size=12pt color=#1f4e8c above=6pt below=3pt
---

{.title}
A page of everything

{.contents levels=1}
Contents

# Words and *their* looks

{align=justify first=5mm}
![A picture](../images/rgba.png){align=right width=12%}Letters may be **strong**, *slanted*, ***both***, [underlined]{.underline}, ~~struck out~~, `of one width`, [red]{color=#c00000}, [marked]{background=#ffff00}, [large]{size=16pt} or [without feet]{font=sans}; there are x[2]{.super} and H[2]{.sub}O, a [link](https://example.org/), and a note.[^one] Слова на двух языках стоят рядом, а достопримечательности переносятся.

{align=right line=150%}
One word was [put in]{.insertion author="Ann" date="2026-12-30T10:00:00"}, another [taken out]{.deletion author="Ann" date="2026-12-30T10:00:00"}, and a thrid is not spelt right.

> What somebody else said
> stands in a little.

# Lists, a table and a program

1. The first
   - one within it
   - [x] and one that is done
2. The second

{.caption align=center}
Table [#]{.number of="Table"}. What there is

{align=center columns=40,30,25mm}
| Thing | How many | Price |
|---|:-:|---:|
| Apples | 12 | 3.50 |
| Груши | 7 | 12.00 |

***

```
fn main() { println!("{}", 6 * 7); }
```

{tabs=60mm:center,190mm:right:dots}
Left&#9;in the middle&#9;at the right

[^one]: It stands at the foot of the page.

[^page-head]: {align=right}
    *One of each*

[^page-foot]: {align=center}
    Page [#]{.page-number} of [#]{.page-count}
