CREATE TABLE `contributions` (
	`owner` text PRIMARY KEY NOT NULL,
	`sample` text NOT NULL,
	`changed` integer NOT NULL
);
--> statement-breakpoint
CREATE INDEX `updated_samples` ON `contributions` (`changed`);