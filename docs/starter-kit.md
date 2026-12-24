# Starter kit

What to buy to use Zonk at home: a Raspberry Pi 4, a Grove Base HAT and a set of Grove parts from Seeed Studio. Everything plugs in, with no soldering or breadboard. This list is for one person.

Prices are what we paid in December 2026, in US dollars, before sales tax. Prices change, so check the links.

> **No affiliation.** Zonk is not affiliated with Amazon, Seeed Studio or any other seller here. These are not affiliate links, and nobody behind Zonk gets a commission or any other payment from a purchase. The links only show the exact parts we used.

## Computer

| Item | Qty | Price | Link | Notes |
|---|---|---|---|---|
| Raspberry Pi 4 Model B, 2 GB (PiShop budget kit: Pi, case, USB-C power supply, heatsinks) | 1 | $105.00 | [Amazon](https://www.amazon.com/dp/B0GRCKSBWV) | 2 GB runs Zonk and a browser tab fine. The 4 GB kit is about $115. Use the official 5.1 V 3 A supply: a weak one causes odd restarts. |
| SanDisk Ultra 64 GB microSDXC (A1) | 1 | $22.90 | [Amazon](https://www.amazon.com/dp/B0B7NXBM6P) | Get a name-brand card rated A1 or A2; both are about as fast on a Pi 4. Cards with no A rating are much slower. |
| Micro-HDMI to HDMI cable, 3.3 ft | 1 | $7.99 | [Amazon](https://www.amazon.com/dp/B0H4V2G1XW) | The Pi 4 has micro-HDMI ports, so an ordinary HDMI cable won't fit. |
| Budget monitor with an HDMI input | 1 | $39.59 | [Amazon](https://www.amazon.com/dp/B0D9Y9ZXR4) | Any HDMI monitor works, and 1080p is plenty. |
| Wired USB keyboard and mouse | 1 | $19.99 | [Amazon](https://www.amazon.com/dp/B073D8VHSN) | Wired means no batteries and no pairing. |

You can skip the monitor, keyboard and mouse if you have them already, or if you'll use Zonk from a laptop's or Chromebook's browser. To write Zonk's system onto the card, you'll need a microSD card reader if your computer has no card slot.

## Grove parts

All from Seeed Studio. Every part here works on the Base HAT's 3.3 V sockets. Each comes with its own Grove cable.

| Item | Seeed part no. | Qty | Price | Link | Zonk socket | Notes |
|---|---|---|---|---|---|---|
| Grove Base HAT for Raspberry Pi | 103030275 | 1 | $5.90 | [Seeed](https://www.seeedstudio.com/Grove-Base-Hat-for-Raspberry-Pi.html) | | Every part plugs into it. Its sockets are 3.3 V only, so check that any part you add works at 3.3 V. |
| Grove Buzzer | 107020000 | 1 | $1.90 | [Seeed](https://www.seeedstudio.com/Grove-Buzzer.html) | Any D | Beeps, notes and tunes. |
| Grove Red LED Button | 111020044 | 1 | $2.70 | [Seeed](https://www.seeedstudio.com/Grove-Red-LED-Button.html) | Any D | One socket runs both the button and its light. |
| Grove Yellow LED Button | 111020045 | 1 | $2.90 | [Seeed](https://www.seeedstudio.com/Grove-Yellow-LED-Button.html) | Any D | One button is enough to start. Three colors make games such as a quiz with an answer button each. |
| Grove Blue LED Button | 111020046 | 1 | $2.90 | [Seeed](https://www.seeedstudio.com/Grove-Blue-LED-Button.html) | Any D | |
| Grove RGB LED Ring (20 WS2813 Mini) | 104020128 | 1 | $10.90 | [Seeed](https://www.seeedstudio.com/Grove-RGB-LED-Ring-20-WS2813-Mini.html) | PWM | Runs on the HAT's power. Keep colors low, about 64 out of 255 or less, when many LEDs are lit: a ring at full brightness needs more power than the socket gives. |
| Grove 16x2 LCD (white on blue) | 104020111 | 1 | $6.50 | [Seeed](https://www.seeedstudio.com/Grove-16x2-LCD-White-on-Blue.html) | I2C | Two lines of text. |
| Grove Ultrasonic Distance Sensor | 101020010 | 1 | $4.99 | [Seeed](https://www.seeedstudio.com/Grove-Ultrasonic-Distance-Sensor.html) | Any D | Make sure it's version 2.0, which works at 3.3 V. |
| Grove mini PIR motion sensor | 101020353 | 1 | $5.90 | [Seeed](https://www.seeedstudio.com/Grove-mini-PIR-motion-sensor-p-2930.html) | Any D | Needs about a minute to warm up after it gets power. |
| Grove Rotary Angle Sensor (P), panel-mount knob | 101020048 | 1 | $3.20 | [Seeed](https://www.seeedstudio.com/Grove-Rotary-Angle-Sensor-P.html) | Any A | Gives 0 to 100 in Zonk. Its cable plugs in at the back, so the knob can poke through a box lid. Seeed's page says 5 V, which is for Arduino; it works at 3.3 V. |

"Any D" is any of the sockets `D5`, `D16`, `D18`, `D22`, `D24` and `D26`, and "Any A" is any of `A0`, `A2`, `A4` and `A6`. The [user guide](user-guide.md) says how each part's blocks work.

Zonk has blocks for every part here. The motion sensor and the LED ring are still being tried on a real Pi, so tell us if they give you trouble.

## Cost

| | Price |
|---|---|
| Computer: Pi kit, card and cable | $135.89 |
| Monitor, keyboard and mouse | $59.58 |
| Grove Base HAT and parts | $47.79 |
| **Total** | **$243.26** |

Add your local sales tax. If you already have a Pi set up, the Grove Base HAT and parts alone are $47.79.
