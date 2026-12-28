# Voices

> **Before this game is ever sold, take out `assets/voices/ground`, `tower`, `approach`, every `controller-*` and every `pilot-*`.** They are cut from recordings whose licence (CC BY-NC-SA 4.0) forbids commercial use.
> If the game is given to anyone else, these folders need the attribution below and stay under the same licence. Without them the controllers and other pilots are simply written only.

Everybody heard on the radio and in the headset is a real person who was recorded speaking. No voice is synthesised, converted or cloned. The recordings were cut, joined, evened out in loudness and filtered like a radio; where a word was never recorded, the line stays written.

| Who in the game | Speaker | Recordings | Licence | Address |
|---|---|---|---|---|
| Weather broadcast (`assets/voices/information`) | Allison Smith | Asterisk core sounds en 1.6.1 (Copyright 2003-2008 Allison Smith) and extra sounds en 1.5.2 (Copyright 2003-2012 Allison Smith) | CC BY-SA 3.0 | http://www.theasteriskvoice.com, https://downloads.asterisk.org/pub/telephony/sounds/ |
| Ground crew (`assets/voices/crew`) | Jay Benham, SoundAnswers Studio | Asterisk core sounds en_GB 1.6.1 and extra sounds en_GB 1.5.2 (Copyright 2008-2013 Jay Benham) | CC BY 3.0 | http://www.soundanswers.com/asterisk/ |

Changed for Altiport: silence trimmed, loudness evened, a few words taken out of longer sentences or joined from two recordings ("runway", "partly cloudy", "mostly cloudy", "cloudy", "qnh", "kilometers"); the radio's sound is added while playing. `scripts/voices.mjs` holds every cut.

**Share alike:** the files in `assets/voices/information` are adaptations of Allison Smith's recordings and stay under CC BY-SA 3.0 if they are ever passed on.

On disk but not used: Asterisk core sounds en_AU (Cameron, CAMSOWN, CC BY 3.0) and en_NZ (Rover Voice Services, see the licence beside them); they have neither greetings nor weather words.

## Controllers and other pilots

| Who in the game | Speaker | Recordings | Licence | Address |
|---|---|---|---|---|
| Ground, Tower, Approach (`assets/voices/ground`, `tower`, `approach`, `controller-1` to `-3`) and other pilots (`assets/voices/pilot-1` ...) | Real controllers and airline crews, not named in the source | Air Traffic Control Communication, Luboš Šmídl, University of West Bohemia, Department of Cybernetics, 2011 (`ZCU_CZ_ATC.rar`, 584 MB, downloaded 27 December 2026 with the player's consent) | CC BY-NC-SA 4.0 | http://hdl.handle.net/11858/00-097C-0000-0001-CCA1-0 |

Changed for Altiport: single words and phrases cut out of the transmissions, levelled, narrowed to the radio's band and brought near one tone colour; the key click and an even hiss are added while playing. No voice was synthesised or converted.
The transcripts do not say who speaks. Speakers were told apart by measuring their voices (`scripts/atc-speakers.mjs`), and `scripts/atc-cast.json` holds which of them plays whom. A controller is one person by that measurement; a pilot is put together from several transmissions of voices that sound alike, so it may be more than one real person.
How it is made: `scripts/atc-inventory.mjs`, `atc-align.mjs`, `atc-speakers.mjs`, `atc-voices.mjs`. What each can say: `docs/atc-voices.md`.
