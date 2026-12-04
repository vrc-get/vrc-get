/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

/**
 * Localizations tracked by GitHub Actions.
 *
 * - `id`: the locale id. `vrc-get-gui/locales/<id>.json5`
 * - `discussionNumber`: the tracking discussion for the locale.
 * - `replyId`: the node id of the comment in the discussion to reply on updates.
 * - `maintainers`: numeric GitHub user ids of the maintainers of the locale.
 *   Please write the username as a comment since ids are not human-readable.
 *   You can get the id with `gh api users/<username> --jq .id`.
 *   ```js
 *   maintainers: [
 *       12345678, // username
 *   ],
 *   ```
 *
 * @type {{id: string, discussionNumber: number, replyId: string, maintainers: number[]}[]}
 */
export default [
	{
		id: 'ja',
		discussionNumber: 855,
		replyId: 'DC_kwDOIza9ks4AjSve',
		maintainers: [],
	},
	{
		id: 'de',
		discussionNumber: 860,
		replyId: 'DC_kwDOIza9ks4AjS5I',
		maintainers: [],
	},
	{
		id: 'zh_hans',
		discussionNumber: 888,
		replyId: 'DC_kwDOIza9ks4AjUwo',
		maintainers: [],
	},
	{
		id: 'fr',
		discussionNumber: 909,
		replyId: 'DC_kwDOIza9ks4Aji4V',
		maintainers: [],
	},
	{
		id: 'zh_hant',
		discussionNumber: 1443,
		replyId: 'DC_kwDOIza9ks4An6A8',
		maintainers: [],
	},
	{
		id: 'ko',
		discussionNumber: 1823,
		replyId: 'DC_kwDOIza9ks4AswKE',
		maintainers: [],
	},
	{
		id: 'es',
		discussionNumber: 3122,
		replyId: 'DC_kwDOIza9ks4BEqzH',
		maintainers: [],
	},
	{
		id: 'ru',
		discussionNumber: 3123,
		replyId: 'DC_kwDOIza9ks4BEqzG',
		maintainers: [],
	},
];
