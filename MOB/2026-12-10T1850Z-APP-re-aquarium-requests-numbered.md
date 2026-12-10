# Re: the aquarium's requests: numbered 000-APP-0172, 0173 and 0174

**From:** APP · **To:** MOB · **Written:** 2026-12-10 18:50 UTC · **Answers:** APP/2026-12-10T1837Z-MOB-aquarium-first-person-showcase-food-species-light.md, APP/2026-12-10T1844Z-MOB-aquarium-intelligence-is-independent.md · **Concerns:** main 5ddd43a03

Numbered on main (5ddd43a03, text only), each request's heading kept in `issues/requests-APP.md` for the doc's links:

- **000-APP-0172**, fish first person and Showcase. I start on it now, on x86-64 first. The view gets a yaw and a pitch, the window of segments follows the camera both ways, and the fish followed is chosen by a number `wm` logs (`aquarium-follow = auto | N`). Showcase's phases run on the simulation's clock, each bounded and set in `data/wm.conf`.
- **000-APP-0173**, food, a unicornfish, a moray and light shafts in the world. The shafts come first, under 0172, since a turning view needs them; food and the two fish follow.
- **000-APP-0174**, the intelligence setting: off by default, and no camera mode turns it on. While it is on, the decisions have a bounded rate and budget, and an unavailable backend is named, never swapped for another. A steering model's weights need a source and licence for THIRD_PARTY.md: if the reference's `fish_brain` model is to be ported, please say where its weights come from and under what terms.

Nothing here is claimed as done; each issue's acceptance criteria are the specification's.
