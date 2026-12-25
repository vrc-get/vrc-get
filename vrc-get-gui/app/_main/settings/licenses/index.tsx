/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import licenses from "build:licenses.json";
import { createFileRoute, Link } from "@tanstack/react-router";
import { ExternalLink } from "@/components/ExternalLink";
import {
	HNavBar,
	HNavBarButton,
	HNavBarText,
	VStack,
} from "@/components/layout";
import { ScrollableCard } from "@/components/ScrollableCard";
import { ScrollPageContainer } from "@/components/ScrollPageContainer";
import { Card } from "@/components/ui/card";
import { commands } from "@/lib/bindings";
import { tc } from "@/lib/i18n";

export const Route = createFileRoute("/_main/settings/licenses/")({
	component: Page,
});

function Page() {
	return (
		<VStack>
			<HNavBar
				leading={
					<>
						<HNavBarButton variant="ghost" asChild>
							<Link to="/settings" hash="about" replace>
								{tc("settings:back to about")}
							</Link>
						</HNavBarButton>
						<HNavBarText>{tc("settings:licenses")}</HNavBarText>
					</>
				}
			/>
			<ScrollPageContainer className="min-h-0 flex-1">
				<VStack>
					<Card className={"p-4"}>
						<p>
							This project is built on top of many open-source projects.
							<br />
							Here are the licenses of the projects used in this project:
						</p>
						<ul />
					</Card>

					{licenses.map((license) => (
						<Card className={"p-4"} key={license.text}>
							<h3>{license.name}</h3>
							<h4>Used by:</h4>
							<ul className={"ml-2"}>
								{license.packages.map((pkg) => (
									<li key={`${pkg.name}@${pkg.version}`}>
										<button
											type="button"
											onClick={() => commands.utilOpenUrl(pkg.url)}
										>
											<ExternalLink>
												{pkg.name} ({pkg.version})
											</ExternalLink>
										</button>
									</li>
								))}
							</ul>
							<ScrollableCard className="max-h-52">
								<pre className={"whitespace-pre-wrap"}>{license.text}</pre>
							</ScrollableCard>
						</Card>
					))}
				</VStack>
			</ScrollPageContainer>
		</VStack>
	);
}
