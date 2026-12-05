/*
 * Copyright (c) 2026 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

// Comments on pull requests that add or change translations, telling whether
// the author is a maintainer of the language and, if not, listing the maintainers
// so that they can be pinged by copy-and-paste.
//
// This script runs on pull_request_target, so it must NOT execute any code from the pull request.
// The locale files of the pull request are only fetched through API and parsed as JSON5.

const json5 = require('json5');

const COMMENT_MARKER = '<!-- localization-pr-comment -->';
const LOCALE_FILE_PATTERN = /^vrc-get-gui\/locales\/([^/]+)\.json5$/;

// Authors (GitHub user ids) for whom we never comment.
const IGNORED_AUTHORS = [
	22656849, // anatawa12
];

/**
 * @param github {import('@octokit/rest').Octokit}
 * @param context {{repo: {owner: string, repo: string}, payload: any}}
 */
module.exports = async ({github, context}) => {
	const {owner, repo} = context.repo;
	const pr = context.payload.pull_request;
	const author = pr.user.login;

	if (IGNORED_AUTHORS.includes(pr.user.id)) {
		console.log(`author ${author} is ignored`);
		return;
	}

	const {default: locales} = await import('./locales.mjs');
	const changes = await collectLocaleChanges(github, owner, repo, pr, locales);

	/** @type {{locale: import('./locales.mjs').default[number], added: number, changed: number, maintainers: string[], isMaintainer: boolean}[]} */
	const results = [];
	for (const change of changes) {
		if (change.added === 0 && change.changed === 0) continue; // removal only
		const maintainerIds = change.locale.maintainers ?? [];
		const isMaintainer = maintainerIds.includes(pr.user.id);
		results.push({
			...change,
			isMaintainer,
			// logins are only needed for the copyable list
			maintainers: isMaintainer ? [] : await Promise.all(maintainerIds.map(id => fetchLogin(github, id))),
		});
	}

	const existing = await findExistingComment(github, owner, repo, pr.number);

	if (results.length === 0) {
		console.log('no added or changed translations');
		if (existing) {
			await github.rest.issues.deleteComment({owner, repo, comment_id: existing.id});
		}
		return;
	}

	const body = buildComment(owner, repo, author, results);

	if (existing) {
		if (existing.body !== body) {
			await github.rest.issues.updateComment({owner, repo, comment_id: existing.id, body});
		}
	} else {
		await github.rest.issues.createComment({owner, repo, issue_number: pr.number, body});
	}
}

/**
 * @param github {import('@octokit/rest').Octokit}
 * @param owner {string}
 * @param repo {string}
 * @param pr {any}
 * @param locales {import('./locales.mjs').default}
 * @return {Promise<{locale: import('./locales.mjs').default[number], added: number, changed: number}[]>}
 */
async function collectLocaleChanges(github, owner, repo, pr, locales) {
	const files = await github.paginate(github.rest.pulls.listFiles, {
		owner, repo, pull_number: pr.number, per_page: 100,
	});

	const localeFiles = [];
	for (const file of files) {
		const match = file.filename.match(LOCALE_FILE_PATTERN);
		if (!match) continue;
		const locale = locales.find(l => l.id === match[1]);
		if (!locale) continue; // en or unknown (newly added) locale
		if (file.status === 'removed') continue;
		localeFiles.push({file, locale});
	}
	if (localeFiles.length === 0) return [];

	// Use merge base so that changes on the base branch are not counted as changes of the PR.
	const compare = await github.rest.repos.compareCommitsWithBasehead({
		owner, repo,
		basehead: `${pr.base.sha}...${pr.head.sha}`,
		per_page: 1,
	});
	const mergeBase = compare.data.merge_base_commit.sha;

	const result = [];
	for (const {file, locale} of localeFiles) {
		const baseFileName = file.status === 'renamed' ? file.previous_filename : file.filename;
		const before = file.status === 'added' ? {} : await fetchTranslation(github, owner, repo, baseFileName, mergeBase);
		const after = await fetchTranslation(github, owner, repo, file.filename, pr.head.sha);

		if (before == null || after == null) {
			// failed to parse; we cannot know the details so treat as changed
			result.push({locale, added: 0, changed: NaN});
			continue;
		}

		// An added key with the same value as a removed key is a rename (e.g. moving keys to another category),
		// which is not a change of translation.
		const removedValues = new Map();
		for (const [key, value] of Object.entries(before)) {
			if (Object.hasOwn(after, key)) continue;
			const json = JSON.stringify(value);
			removedValues.set(json, (removedValues.get(json) ?? 0) + 1);
		}

		let added = 0;
		let changed = 0;
		for (const [key, value] of Object.entries(after)) {
			const json = JSON.stringify(value);
			if (Object.hasOwn(before, key)) {
				if (JSON.stringify(before[key]) !== json) changed++;
			} else if (removedValues.get(json) > 0) {
				removedValues.set(json, removedValues.get(json) - 1);
			} else {
				added++;
			}
		}
		result.push({locale, added, changed});
	}
	return result;
}

/**
 * @return {Promise<Record<string, unknown> | null>} null if failed to parse
 */
async function fetchTranslation(github, owner, repo, path, ref) {
	const response = await github.rest.repos.getContent({
		owner, repo, path, ref,
		mediaType: {format: 'raw'},
	});
	try {
		const parsed = json5.parse(String(response.data));
		return parsed?.translation ?? {};
	} catch (e) {
		console.warn(`failed to parse ${path}@${ref}: ${e}`);
		return null;
	}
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

async function findExistingComment(github, owner, repo, issueNumber) {
	const comments = await github.paginate(github.rest.issues.listComments, {
		owner, repo, issue_number: issueNumber, per_page: 100,
	});
	return comments.find(c => c.user?.type === 'Bot' && c.body?.startsWith(COMMENT_MARKER));
}

function buildComment(owner, repo, author, results) {
	const lines = [
		COMMENT_MARKER,
		'### Localization changes',
		'',
		'This pull request adds or changes translations for the following languages.',
		'',
	];

	for (const {locale, added, changed, maintainers, isMaintainer} of results) {
		const discussion = `https://github.com/${owner}/${repo}/discussions/${locale.discussionNumber}`;
		const stats = Number.isNaN(changed) ? 'failed to parse the file' : `${added} added, ${changed} changed`;
		lines.push(`#### \`${locale.id}\` (${stats})`);
		lines.push('');
		if (isMaintainer) {
			lines.push(`The author (\`${author}\`) is a maintainer of this language.`);
		} else if (maintainers.length === 0) {
			lines.push(`The author is not a maintainer of this language, and no maintainers are registered in \`.github/scripts/locales.mjs\`. See the [tracking discussion](${discussion}).`);
		} else {
			lines.push(`The author is not a maintainer of this language. Maintainers ([tracking discussion](${discussion})):`);
			lines.push('');
			lines.push('```');
			lines.push(maintainers.map(m => `@${m}`).join(' '));
			lines.push('```');
		}
		lines.push('');
	}

	return lines.join('\n');
}
