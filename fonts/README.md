# Fsm Sans

The font of PNG images (`svg::png`, `fsm export -o <image>.png`): every text is drawn with it, whatever the computer, so
an image is the same everywhere; a character it lacks comes from the system's fonts where there are some.

It is Liberation Sans 2.1.5 (Arial's widths, which the drawing's text estimate follows), regular, bold and italic,
trimmed to Latin, Greek and Cyrillic characters and general punctuation, without hinting, and renamed, as the SIL Open Font License
requires of a modified font whose name is reserved ("Liberation"). License: [OFL.txt](OFL.txt).

To make the files again from Liberation Sans's TTF files (`pip install fonttools`):

```sh
for style in Regular Bold Italic; do
  python3 subset.py LiberationSans-$style.ttf FsmSans-$style.ttf $style
done
```
