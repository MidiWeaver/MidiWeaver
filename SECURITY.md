# Security

## Report a problem
Please do not open a public issue. [Report it in private](https://github.com/MidiWeaver/MidiWeaver/security/advisories/new) on GitHub: only the maintainers see it. Say what someone could do, and how to see it happen.

This is a small project, made in spare time. You will have an answer as soon as possible, and your name in the published advisory if you wish.

## Versions
There is no release yet. Problems are fixed in the latest version of `main` only.

## What to expect
MidiWeaver runs as an ordinary user. Only [the web page](docs/guides/web.md) listens to the network, and only once it is turned on. It is made for a home network or your own Wi-Fi:

- It asks for a code, which allows everything that the page does.
- It has no encryption (no HTTPS). Someone on the same Wi-Fi could read the code: this is known, and the guide says so.

These are worth a report, for example:

- doing something in the page without the code;
- reading or writing a file outside the folder of the configuration;
- stopping the engine from the network;
- another website that acts on the page of someone who visits it.
