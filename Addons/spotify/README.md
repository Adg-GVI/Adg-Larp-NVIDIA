# Spotify

The user's own Spotify in the game: a station of its own on the car radio, beside the game's, plays it, with the song's
cover, artist and title on the radio wheel, and the phone has a Spotify app. It needs Spotify Premium and a Soloist key of
the user's own; nothing of Spotify's is in the repository or a release.

- **Switch**: F10, Addons, Spotify; `addon_spotify` in `settings.ini`; `LARP_SPOTIFY=1` or `0` for one run. On unless
  chosen. It counts from the next start; the station's own switch on its page counts at once.
- **Set up**: on its page there (F10, Addons, Spotify), in the running game: the key, Spotify's player, the pick in the user's
  Spotify app, and search with a Client ID. Until there is a key the game is as if it were not in it.
- **In the game**: tune to "Spotify", the last station on the wheel, or open the Spotify icon at the end of the phone's home screen.
- **Settings**: `<data>\spotify\spotify.ini`: `station` (`on` or `off`), `device`, and `enabled`, the answer to a question older versions asked.
- **Docs**: `docs/topics/spotify.md`.
- **Credits**: the idea comes from drkm9743's kyty-spotify-fm; none of its code is here.
