/**
 * Category landing-page copy — **drafts, pending editorial approval**.
 *
 * Why a file and not the database: the taxonomy is managed in Admin → Taxonomy, whose entity has
 * no long-form body and whose public DTO the frozen HTTP contract fixes (ADR-069). Adding a column
 * would change a shipped schema and a documented response for a content problem. So the prose lives
 * here as structured data, the same way the legal documents do (ADR-079), keyed by category slug.
 *
 * Rules the text obeys:
 *
 * - **150–300 words per category**, original, written for that category alone.
 * - **No explicit content.** These pages describe a genre, its emotional engine and how to read
 *   around it. They never quote a story, describe a scene or carry an excerpt.
 * - `status: "draft"` until a human signs it off. The page renders drafts (a landing page with no
 *   description is the thin content this work exists to remove) — flipping the value to
 *   `"approved"` is the editorial decision, and nothing else needs to change.
 *
 * A category with no entry renders no prose block at all: the page never prints a placeholder.
 */

export type CategoryIntroStatus = "draft" | "approved";

export type CategoryIntro = {
  /** `draft` until an editor has read and accepted the text. */
  status: CategoryIntroStatus;
  /** ISO date the text was written or last edited. */
  updated: string;
  /** Two to four paragraphs; rendered in order under one `<h2>`. */
  paragraphs: readonly string[];
};

export const CATEGORY_INTROS: Readonly<Record<string, CategoryIntro>> = {
  fantasy: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Fantasy starts with a rule the world did not have before: a door that opens only at dusk, a debt owed to something older than the kingdom, a magic that costs more than it gives. The pleasure of the genre is watching a writer build that rule honestly and then hold to it, so the reader can feel the story think.",
      "The best fantasy stories are less about the spell and more about the people who have to live beside it. Maps and prophecies matter, but so do small choices — whether a character tells the truth, whether they share the last of the bread, whether they turn back. Writers here tend to build their worlds slowly and trust readers to keep up.",
      "Browse this shelf for magic, quests and imagined places, then look at Fairy Tales for older shapes retold, or Supernatural when the wonder turns to dread. Every story lists its tags and opens with a free chapter, so a world can be tested before you commit to a long series.",
    ],
  },
  "science-fiction": {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Science fiction takes one change — a technology, a discovery, a shift in how people live — and follows it until it becomes a story about us. The genre is less a setting than a question: what does this invention ask of the people who use it, and what do they answer?",
      "Good science fiction keeps the human scale. A colony ship is interesting because somebody is homesick on it; an artificial intelligence matters because a person trusted it. Writers here balance the idea against the ordinary texture of life inside it, which is what makes a strange future feel lived in rather than explained.",
      "Explore this shelf for space opera, first contact, time travel and near-future speculation, then look at Dystopia when the system itself is the antagonist or Steampunk when the technology runs on brass and steam. Each story carries tags and a free opening chapter. Tags make it easy to find the subgenre you want inside a big idea, and the first chapter is always free to sample.",
    ],
  },
  mystery: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "A mystery is a promise: something is wrong, and the reader is invited to find out why. The genre runs on fair play — clues placed in plain sight, a solution that makes the earlier chapters click into a different shape — and on the particular joy of suspecting everyone for a few pages at a time.",
      "Writers here spend as much care on the setting as on the puzzle. A small town with a long memory, a hotel in the off-season, an archive nobody has opened in years: places like these do half the work, because the reader already senses the secret behind the door. Amateur detectives and professionals both appear, and both are usually wrong at least once.",
      "Start here for whodunits and classic puzzle plots, then look at Crime when the tone darkens, Thriller when the stakes are raised, or Cozy Mystery tags when you want the gentler end of the shelf. Free opening chapters make it easy to sample a voice.",
    ],
  },
  thriller: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "A thriller works on forward motion. Every chapter tightens the clock, narrows the exits or raises what the character stands to lose, and the reader keeps turning pages because stopping at the wrong moment feels impossible. The genre rewards writers who understand pace as a craft.",
      "What separates a good thriller from a loud one is the character underneath the pressure. Readers follow a person who is competent but not invincible, who makes one choice the plot can exploit, and whose stakes are personal enough to feel real. Writers here keep the action legible and let the consequences land.",
      "Browse this shelf for suspense, chase stories and stories with a hidden hand, then look at Mystery when the puzzle matters more than the pace, or Crime for the procedural side. Every story is tagged and the first chapter is free. If you like a story that keeps its foot on the pedal, this is the shelf to start on.",
    ],
  },
  romance: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "A romance is a story about two people finding their way towards each other, and about everything that stands in the way. The genre's engine is emotional honesty: readers want to watch the characters choose each other on purpose, not by accident, and to believe the choice at the end.",
      "Writers here tend to pay attention to the small beats — the first conversation that goes wrong, the letter not sent, the moment one of them realises. Slow-burn stories take their time, while others move quickly. Whatever the pace, the shelf expects characters with interior lives and a relationship the reader can root for.",
      "Read this category for contemporary, historical and quiet romances alike, then look at Drama for the harder version of the same questions or Slice of Life for the everyday texture around a relationship. Free opening chapters are available on every story. Every story is tagged so you can find the tone — playful, slow or bittersweet — before you begin.",
    ],
  },
  "historical-fiction": {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Historical fiction sets a story in the past and asks the reader to live there for a while. The pleasure is the texture — the work of a household, the sound of a street, the way a letter took weeks to arrive — and the tension of watching people make decisions inside limits they did not choose.",
      "The strongest stories on this shelf use history as a frame rather than a costume. Writers research the period and then let the research recede, so a character's dilemma feels immediate instead of educational. A siege, a harvest, a voyage or a single changing season can carry an entire novel.",
      "Browse this shelf for stories set in earlier centuries or in living memory, then look at Adventure for the journey, or Romance for the relationships inside the period. Every story is tagged and opens with a free chapter, so an era can be sampled first.",
    ],
  },
  adventure: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Adventure is the genre of the road, the map with a blank corner and the risk that comes with stepping off the known path. Readers come for momentum: a goal far away, a series of obstacles that grow in seriousness, and companions whose loyalties are tested on the way.",
      "The stories here range from survival tales to treasure hunts to long crossings, but they share a respect for physical detail. Writers describe what a journey costs — hunger, weather, the wrong turn — so that the arrival feels earned. A quiet chapter between two dangers often does more work than the danger itself.",
      "Start here for quests and journeys, then look at Fantasy for a magical version, or Science Fiction for a voyage into space. Every story lists its tags and gives away a first chapter, so you can see whether the pace suits you. Tags such as quest, survival and road trip narrow the shelf further.",
    ],
  },
  drama: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Drama is about conflict between people who are tied to each other and cannot simply walk away: a family, a workplace, a small community, a friendship with a long history. The stakes are emotional rather than physical, and the story lives in the choices people make when every option costs something.",
      "Writers on this shelf usually care most about character. What does a person want, what do they pretend to want, and what do they owe the people around them? The best stories let both sides of an argument be right, so the reader keeps moving their sympathies from chapter to chapter.",
      "Browse this category for family sagas, quiet conflicts and moral crossroads, then look at Romance for the relational focus or Literary Fiction for language-led work. All stories are tagged and open with a free chapter. Tags such as family secret and small town point to the quieter conflicts, and the first chapter is free.",
    ],
  },
  horror: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Horror works on dread — the feeling that something is wrong before anything has happened, and that ordinary rooms have become less safe than they were a page ago. The genre is patient and pays attention to what is not shown, because the reader's imagination is always braver than any description.",
      "Writers here lean on atmosphere: weather, sound, a detail that does not quite fit. The best stories stay grounded in ordinary life until the ordinary starts to bend, and they remember that the reader is on the side of the character in the dark. Ghost stories, uncanny houses and slower psychological horror all have their place.",
      "Read this shelf for ghosts and the strange, then look at Supernatural for a wider frame or Thriller when the danger is human. Every story carries its tags and a free opening chapter. Tags such as ghost story and old house narrow the shelf, and each opening chapter is free to read.",
    ],
  },
  crime: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Crime fiction looks at what people do when the rules are off the table, and at the machinery that tries to put them back. A crime story can be a police procedural, a heist, a retrospective look at an old case or the slow unwinding of a decision made years ago. The genre's cold clarity is its appeal.",
      "Writers here usually care about consequence. A crime is not a puzzle box to be emptied; it leaves a wake through the lives around it, and the strongest stories follow that wake as closely as the crime itself. Detectives, offenders and bystanders all get interior lives, and nobody comes out unchanged.",
      "Browse this category for investigation and its aftermath, then look at Mystery for the classic puzzle, or Thriller when the pace takes over. Every story is tagged and the opening chapter is free. Tags such as detective, heist and whodunit help you pick the angle you want.",
    ],
  },
  "literary-fiction": {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Literary fiction is character-led storytelling written for the language itself — a shelf for readers who notice sentences and like to reread them. The events may be small, but the attention given to them is not, and the story tends to trust the reader rather than explain itself.",
      "Stories here often turn on an internal shift: a realisation, a refusal, a question a character finally asks. Writers use structure to do some of the work — a fragment, a second voice, a timeline that folds back — and they are usually more interested in ambiguity than in resolution.",
      "Read this category for quiet, exact prose and open endings, then look at Drama for a more plot-forward approach or Short Stories if you prefer the form in one sitting. Every story lists its tags and opens with a free chapter. Tags such as unreliable narrator and multiple point of view describe the shape of a piece.",
    ],
  },
  humor: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Comedy is harder than it looks, and the stories on this shelf respect the craft. A humorous story works through timing, misplaced certainty and characters who take their own problems completely seriously. The reader laughs because the situation is recognisable, not because the narrator asked for it.",
      "Writers here tend to write from character: the flatmate who cannot be early, the committee that decides everything twice, the trip that goes wrong one small step at a time. The best comedy usually has a real story underneath, which is why it holds up when the first joke has landed.",
      "Browse this category for light-hearted stories and comic situations, then look at Slice of Life for everyday texture or Romance for the gentle, funny end of the shelf. Free opening chapters are available on every story. Tags such as small town, festival and road trip point to the lighter corners of the catalogue, and every first chapter is free.",
    ],
  },
  "slice-of-life": {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Slice of life is the genre of ordinary days, told with enough care that the ordinary feels worth reading. A kitchen, a bus route, a neighbourhood bookshop: what matters is the quality of attention, not the size of the event, and change usually arrives in small increments.",
      "Stories on this shelf often feel like a long conversation. Writers notice what people say — and what they avoid saying — and let the season or the setting carry the mood. There is usually no villain and no deadline, only people living beside one another, which turns out to be enough to make a story.",
      "Read this category for calm, character-driven stories, then look at Drama when conflict enters the room or Humor for the lighter end of the same everyday world. Every story is tagged and opens with a free chapter. Tags such as small town, bookstore and winter describe the season a story lives in.",
    ],
  },
  "fairy-tales": {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Fairy tales are old shapes that keep finding new homes: the bargain, the three tasks, the gift that cannot be returned. The genre is built on pattern and repetition, and the reader's pleasure comes from recognising the shape and then seeing how a writer bends it.",
      "The stories on this shelf range from retellings to original tales that simply borrow the form. Writers often keep the plain, declarative voice of folklore, which makes the strange events land with more weight. A good retelling does not merely update the details; it finds the question the old tale was always asking.",
      "Start here for folklore, fables and retellings, then look at Fantasy for longer journeys or Supernatural when the tale turns uncanny. Every story lists its tags and opens with a free chapter. Tags such as retelling, folklore and mythology describe the shape a tale takes here, and the free first chapter makes sampling easy.",
    ],
  },
  western: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "The Western lives on the frontier between order and the absence of it: a town with a single street, a long ride between water, an old score walking back into view. The genre is spare by tradition, and its rhythms — the wait at the window, the saddle before dawn — are part of the appeal.",
      "Writers here use the landscape as a character. Distance means something, weather means something, and the law arrives late if it arrives at all. Stories range from quiet character studies to slow chases, and the strongest ones keep the moral questions open long after the dust settles.",
      "Browse this shelf for frontier stories and long rides, then look at Adventure for the journey or Historical Fiction for a period setting. Every story is tagged and the opening chapter is free. Tags such as survival, small town and journey describe the ride, and the free first chapter shows you the tone.",
    ],
  },
  "coming-of-age": {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Coming of age is the genre of firsts: the first decision made without a guide, the first friendship that changes shape, the first time an easy answer no longer fits. The story is usually small in scale and large in consequence, because the reader knows this stretch of life is load-bearing.",
      "Writers here pay attention to the moment a young person moves from reacting to choosing. The setting can be a school, a summer town, a first job or a family move; what matters is the honesty of the change. The best stories resist easy endings and leave their characters at the start of something rather than the end.",
      "Read this category for growth, friendship and first choices, then look at Drama for the family side of it or Slice of Life for the everyday texture. Every story lists its tags and opens with a free chapter. Tags such as friendship and academy point to the setting of a story.",
    ],
  },
  supernatural: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Supernatural stories bring ghosts, spirits and things that do not belong to the ordinary world into the ordinary world anyway. The genre asks what changes when the unseen becomes part of daily life — a house that keeps a voice, a town that remembers someone who left, a rule that must be kept at dusk.",
      "Writers here usually find it more interesting to make the supernatural ordinary than to make it spectacular. A spirit has a reason to be there; a haunting has a cost for the living. That restraint is what makes the uncanny feel personal, and it is why the stories on this shelf work as character stories as much as mysteries.",
      "Browse this category for ghosts, spirits and the uncanny, then look at Horror when dread takes over or Fantasy for a wider imagined world. Every story is tagged and opens with a free chapter. Tags such as ghost story, folklore and old house point to the kind of haunting to expect.",
    ],
  },
  dystopia: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Dystopia imagines a world under pressure — a rule that admits no exception, a system that has learned to be gentle about the harm it does — and watches what the people inside it choose. The genre's appeal is not despair but clarity: a society pushed to its limit makes familiar questions visible again.",
      "Writers here tend to think about the ordinary life of their invented world: what people eat, what they are told, what they are not allowed to remember. The strongest stories stay close to one character rather than mapping the whole system, and they let hope exist without making it easy.",
      "Read this category for worlds under pressure and the people who push back, then look at Science Fiction for the invention behind the system or Thriller for the pace of the escape. Every story lists its tags and opens with a free chapter. Tags such as post-apocalyptic, rebellion and artificial intelligence mark the kind of system at work.",
    ],
  },
  steampunk: {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "Steampunk takes the past as it might have been: brass, steam, gaslight and invention out of its time. Airships cross clouded cities, clockwork does the work of engines, and the social order of the nineteenth century is stretched to breaking by a technology nobody planned for.",
      "The stories here are as interested in the machinery of society as in the machinery of the engines. Writers build their worlds with care — the sound of a workshop, the etiquette of a drawing room, the black market in parts — and the plot usually pits an individual with the right skill against a system that wants it used its own way.",
      "Browse this shelf for brass and invention, then look at Fantasy for a magical aesthetic or Adventure for a journey through the same world. Every story is tagged and the opening chapter is free. Tags such as academy, city and kingdom describe the world outside the workshop.",
    ],
  },
  "short-stories": {
    status: "draft",
    updated: "2026-12-21",
    paragraphs: [
      "A short story is a complete thing told in a single sitting: one incident, one idea, one turn, and an ending that closes the door behind the reader. The form asks for precision, and the best stories on this shelf know exactly how much they need to say.",
      "Writers here work across genres — a ghost story, a comic accident, a quiet breakup, a mystery in eight pages — but they share a respect for compression. Characters are drawn with a few precise details, the setting does more work than it would in a novel, and the last line is usually the reason the story existed at all.",
      "Read this category when you have ten minutes, then look at any genre shelf for the longer version of the same interest or Slice of Life for the everyday mode. Every story is tagged and the first chapter is free. Tags such as standalone and novella describe the length of a piece as well as its mood.",
    ],
  },
  // --- end of intros ---
};

/** The intro for one category slug, or `null` when the shelf has no copy yet. */
export function categoryIntro(slug: string): CategoryIntro | null {
  return CATEGORY_INTROS[slug] ?? null;
}

/** Word count of an intro, so a test can hold the 150–300 contract. */
export function categoryIntroWordCount(intro: CategoryIntro): number {
  return intro.paragraphs.join(" ").split(/\s+/).filter(Boolean).length;
}
