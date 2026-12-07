/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

const fs = require('node:fs/promises');
const json5 = require('json5');

// Those keys are optional; they are not required to be translated and might be translated only by some locales.
const optionalKeys = [
	"projects:manage:dialog:downgrade major vrchat supported",
	"projects:manage:dialog:downgrade major vrchat unsupported",
	"projects:manage:dialog:downgrade minor vrchat supported",
	"projects:manage:dialog:downgrade minor vrchat unsupported",
	"projects:manage:dialog:upgrade minor vrchat supported",
	"projects:manage:dialog:upgrade minor vrchat unsupported",
	"projects:manage:dialog:upgrade major vrchat supported",
	"projects:manage:dialog:upgrade major vrchat unsupported",
]

/**
 * @param github {import('@octokit/rest').Octokit}
 * @param context {{repo: {owner: string, repo: string}}}
 */
module.exports = async ({github, context}) => {
	if (context.repo.owner !== 'vrc-get') return;

	const {owner, repo} = context.repo;
	const {default: locales} = await import('./locales.mjs');

	/** @type {{missingCount: number, extraCount: number, id: string, discussionNumber: number}[]}  */
	const localeData = [];

	/** @type {Map<number, Promise<string>>} */
	const loginCache = new Map();
	const fetchLoginCached = id => {
		if (!loginCache.has(id)) loginCache.set(id, fetchLogin(github, id));
		return loginCache.get(id);
	};

	for (const locale of locales) {
		const maintainers = await Promise.all(locale.maintainers.map(fetchLoginCached));
		const proceed = await processOneLocale(github, owner, repo, locale.discussionNumber, locale.replyId, locale.id, maintainers);
		localeData.push({
			id: locale.id,
			discussionNumber: locale.discussionNumber,
			missingCount: proceed.missingCount,
			extraCount: proceed.extraCount,
		})
	}

	// 894 is English Localization and Text Representation
	await updateRootLocale(github, owner, repo, 894, localeData);
}

/**
 *
 * @param github {import('@octokit/rest').Octokit}
 * @param owner {string}
 * @param repo {string}
 * @param number {number}
 * @param replyToId {string}
 * @param localeId {string}
 * @param maintainers {string[]} usernames of the maintainers
 * @return {Promise<{missingCount: number, extraCount: number}>}
 */
async function processOneLocale(github, owner, repo, number, replyToId, localeId, maintainers) {
	const enJson = json5.parse(await fs.readFile(`vrc-get-gui/locales/en.json5`, "utf8"));
	const enKeys = normalizeKeys(Object.keys(enJson.translation));
	const transJson = json5.parse(await fs.readFile(`vrc-get-gui/locales/${localeId}.json5`, "utf8"));
	const transKeys = normalizeKeys(Object.keys(transJson.translation));

	const {missingList: missingKeys, extraList: extraKeys} = missingAndExtras(enKeys, transKeys);

	const newData = {
		missingKeys,
		extraKeys,
	};

	const newAutoPart = `**Missing Keys:**\n${listToMarkdown(missingKeys)}\n\n**Excess Keys:**\n${listToMarkdown(extraKeys)}\n`;

	const {discussionId, previousJson: dataJson} = await updateComment(github, owner, repo, number, newAutoPart, newData, {maintainers});
	dataJson.missingKeys ??= [];
	dataJson.extraKeys ??= [];

	// create comment if there are new missing / extra keys
	const {extraList: newlyAddedMissingKeys} = missingAndExtras(normalizeKeys(dataJson.missingKeys), missingKeys);
	const {extraList: newlyAddedExtraKeys} = missingAndExtras(normalizeKeys(dataJson.extraKeys), extraKeys);
	if (newlyAddedMissingKeys.length > 0 || newlyAddedExtraKeys.length > 0) {
		const text = `
There are new missing / excess keys in the translation. Please update the translation!

**New Missing Keys:**

${listToMarkdown(newlyAddedMissingKeys)}

**New Excess Keys:**

${listToMarkdown(newlyAddedExtraKeys)}
`

		await github.graphql(`
			mutation($discussionId: ID!, $replyToId: ID!, $body: String!) {
				addDiscussionComment(input: {discussionId: $discussionId, replyToId: $replyToId, body: $body}) {
					comment {
						body
					}
				}
			}
		`, {discussionId, replyToId, body: text});
	}

	return {
		missingCount: missingKeys.length,
		extraCount: extraKeys.length,
	}
}

/**
 * Updates the root locale configuration for a specified repository.
 *
 * @param {import('@octokit/rest').Octokit} github - The GitHub API client instance used to interact with the GitHub API.
 * @param {string} owner - The owner of the repository where the root locale is to be updated.
 * @param {string} repo - The name of the repository where the root locale is to be updated.
 * @param {number} number
 * @param {{missingCount: number, extraCount: number, id: string, discussionNumber: number}[]} localeData - The locale data object containing the updated root locale configuration.
 * @return {Promise<void>} A promise that resolves to the API response for the update operation.
 */
async function updateRootLocale(github, owner, repo, number, localeData) {
	let table = "| locale | missing count | exceeding count | link |\n" +
		"| -- | -- | -- | -- |\n"
	for (let {missingCount, extraCount, id, discussionNumber} of localeData) {
		table += `| ${id} | ${missingCount} | ${extraCount} | [link](https://github.com/${owner}/${repo}/discussions/${discussionNumber}) |\n`;
	}

	await updateComment(github, owner, repo, number, table, {});
}

/**
 * @template T
 * @param beforeList {T[]}
 * @param afterList {T[]}
 * @return {{missingList: T[], extraList: T[]}}
 */
function missingAndExtras(beforeList, afterList) {
	const missingList = beforeList.filter(key => !afterList.includes(key)).filter(key => !optionalKeys.includes(key));
	const extraList = afterList.filter(key => !beforeList.includes(key)).filter(key => !optionalKeys.includes(key));

	return {missingList, extraList};
}

function listToMarkdown(values) {
	return values.length === 0 ? 'nothing' : values.map(key => `- \`${key}\``).join('\n')
}

/**
 *
 * @param github {import('@octokit/rest').Octokit}
 * @param owner {string}
 * @param repo {string}
 * @param number {number}
 * @param content {string} the updated content
 * @param newData {object} data stored in the comment
 * @param options {{maintainers?: string[]}}
 *   maintainers: if specified, the mentions between maintainers markers in the manual part are replaced.
 * @return {Promise<{previousJson: object, discussionId:string}>}
 */
async function updateComment(
	github,
	owner, repo, number,
	content,
	newData,
	{maintainers} = {},
) {
	/** @type {{data: {repository: {discussion: {body: string}}}}} */
	const result = await github.graphql(`
		query($owner: String!, $repo: String!, $number: Int!) {
			repository(owner: $owner, name: $repo) {
				discussion(number: $number) {
					body
					id
				}
			}
		}
		`, {owner, repo, number})

	const body = result.repository.discussion.body;
	const discussionId = result.repository.discussion.id;

	const dataJsonLinePrefix = "prevData: ";
	const autoPartStart = "<!-- github actions update start -->";
	const autoPartEnd = "<!-- github actions update end -->";

	const split = body.split(autoPartStart, 2);
	let manualPart = split[0];
	if (maintainers) {
		manualPart = replaceMaintainers(manualPart, maintainers, number);
	}
	const temp = split[1] ?? '';
	const split1 = temp.split(autoPartEnd, 2);
	const autoPart = split1[0];
	const postAutoPart = split1[1] ?? '';

	const dataJsonLine = autoPart.split(/\r?\n/).find(l => l.startsWith(dataJsonLinePrefix));
	const previousJson = dataJsonLine ? JSON.parse(dataJsonLine.slice(dataJsonLinePrefix.length)) : {};

	const newBody = `${manualPart}${autoPartStart}
${content}
<!-- data part
${dataJsonLinePrefix}${JSON.stringify(newData)}
-->
${autoPartEnd}${postAutoPart}`;

	// skip if unchanged to avoid unnecessary edit history
	if (newBody !== body) {
		await github.graphql(`
			mutation($discussionId: ID!, $body: String!) {
				updateDiscussion(input: {discussionId: $discussionId, body: $body}) {
					discussion {
						body
					}
				}
			}
		`, {discussionId, body: newBody});
	}

	return {
		previousJson,
		discussionId,
	}
}

const maintainersStart = "<!-- maintainers start -->";
const maintainersEnd = "<!-- maintainers end -->";

/**
 * Replaces the mentions between maintainers markers with the maintainers in locales.mjs.
 * The markers look like:
 * `The maintainers of Japanese localization are <!-- maintainers start -->@foo and @bar<!-- maintainers end -->.`
 *
 * @param text {string}
 * @param maintainers {string[]}
 * @param number {number} discussion number for logging
 * @return {string}
 */
function replaceMaintainers(text, maintainers, number) {
	const start = text.indexOf(maintainersStart);
	const end = text.indexOf(maintainersEnd, start);
	if (start === -1 || end === -1) {
		console.warn(`maintainers markers not found in discussion #${number}`);
		return text;
	}
	return text.slice(0, start + maintainersStart.length) + formatMentions(maintainers) + text.slice(end);
}

/**
 * @param names {string[]}
 * @return {string} like "@foo", "@foo and @bar", "@foo, @bar and @baz"
 */
function formatMentions(names) {
	const mentions = names.map(n => `@${n}`);
	if (mentions.length === 0) return 'not assigned yet';
	if (mentions.length === 1) return mentions[0];
	return `${mentions.slice(0, -1).join(', ')} and ${mentions[mentions.length - 1]}`;
}

/**
 * Resolves the current username from the numeric user id, since usernames can be changed.
 *
 * @param github {import('@octokit/rest').Octokit}
 * @param id {number}
 * @return {Promise<string>}
 */
async function fetchLogin(github, id) {
	const response = await github.request('GET /user/{account_id}', {account_id: id});
	return response.data.login;
}

/**
 * @param keys {string[]}
 * @return {string[]}
 */
function normalizeKeys(keys) {
	return keys.map(k => k.replace(/_(one|other)/, ''));
}

if (require.main === module) {
	const {Octokit} = require('@octokit/rest');
	module.exports({
		github: new Octokit({auth: process.env.GITHUB_TOKEN}),
		context: {
			repo: {
				owner: process.env.REPO_OWNER,
				repo: process.env.REPO_NAME,
			},
		},
	});
}
