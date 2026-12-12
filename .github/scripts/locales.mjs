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
		maintainers: [
			22656849, // anatawa12
			61457993, // Sayamame-beans
		],
	},
	{
		id: 'de',
		discussionNumber: 860,
		replyId: 'DC_kwDOIza9ks4AjS5I',
		maintainers: [
			8122264, // JustBuddy
		],
	},
	{
		id: 'zh_hans',
		discussionNumber: 888,
		replyId: 'DC_kwDOIza9ks4AjUwo',
		maintainers: [
			63995099, // lonelyicer
			42287372, // Misaka-L
		],
	},
	{
		id: 'fr',
		discussionNumber: 909,
		replyId: 'DC_kwDOIza9ks4Aji4V',
		maintainers: [
			4519853, // Spokeek
		],
	},
	{
		id: 'zh_hant',
		discussionNumber: 1443,
		replyId: 'DC_kwDOIza9ks4An6A8',
		maintainers: [
			97604181, // yelandiealma
		],
	},
	{
		id: 'ko',
		discussionNumber: 1823,
		replyId: 'DC_kwDOIza9ks4AswKE',
		maintainers: [
			17797795, // CirnoV
		],
	},
	{
		id: 'es',
		discussionNumber: 3122,
		replyId: 'DC_kwDOIza9ks4BEqzH',
		maintainers: [
			20586532, // xaeky
		],
	},
	{
		id: 'ru',
		discussionNumber: 3123,
		replyId: 'DC_kwDOIza9ks4BEqzG',
		maintainers: [
			97440819, // HugPhiluu
		],
	},
];
