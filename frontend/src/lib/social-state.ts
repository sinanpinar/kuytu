/**
 * Social island shapes. Pure module (no `server-only`), because the client island seeds its
 * state from the same type the server fetch returns.
 */
export type SocialState = {
  liked: boolean;
  likeCount: number;
  favorited: boolean;
  favoriteCount: number;
  followed: boolean;
  followerCount: number;
  /** How many accounts the profile's owner follows (the author page's second follow counter). */
  followingCount: number;
};

export type SocialStateResult = {
  state: SocialState;
  /** `false` when the token was rejected (expired session): the island invites a sign-in. */
  signedIn: boolean;
};

/** Neutral starting point when no state could be read (never used for a successful response). */
export const ANONYMOUS_SOCIAL_STATE: SocialState = {
  liked: false,
  likeCount: 0,
  favorited: false,
  favoriteCount: 0,
  followed: false,
  followerCount: 0,
  followingCount: 0,
};
