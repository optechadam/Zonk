// What Morse code spells, and tidying what kids type.

const LETTERS = {
  ".-": "A", "-...": "B", "-.-.": "C", "-..": "D", ".": "E", "..-.": "F", "--.": "G",
  "....": "H", "..": "I", ".---": "J", "-.-": "K", ".-..": "L", "--": "M", "-.": "N",
  "---": "O", ".--.": "P", "--.-": "Q", ".-.": "R", "...": "S", "-": "T", "..-": "U",
  "...-": "V", ".--": "W", "-..-": "X", "-.--": "Y", "--..": "Z",
  "-----": "0", ".----": "1", "..---": "2", "...--": "3", "....-": "4",
  ".....": "5", "-....": "6", "--...": "7", "---..": "8", "----.": "9",
};

/** The longest code a block can hold. */
export const MOST = 200;

/** Turns what some devices type by themselves back into dots and dashes, and drops the rest. */
export function tidy(code) {
  return String(code)
    .replaceAll("…", "...")
    .replaceAll("—", "--")
    .replace(/[–−_]/g, "-")
    .replaceAll("·", ".")
    .replace(/\s/g, " ")
    .replace(/[^.\-/ ]/g, "")
    .slice(0, MOST);
}

/** What the code spells. A pattern that isn't a letter or number is "?". */
export function spell(code) {
  const word = (part) => part.split(" ").filter(Boolean).map((letter) => LETTERS[letter] ?? "?").join("");
  return tidy(code).split("/").map(word).filter(Boolean).join(" ");
}
