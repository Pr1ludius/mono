# Mono Terms of Use

**Effective date:** 4 December 2026

These Terms of Use ("Terms") set out the rules for using Mono, a calendar and to-do app, and its website at https://monocalendar.app. If anything is unclear, write to hello@monocalendar.app.

## 1. Who provides Mono

Mono is made and maintained by Pr1ludius, an individual developer ("we", "us"). It is a personal open-source project, not a company product.

"Mono" means the app in every form we publish: the web version that runs in your browser, the installable web app, the macOS app and its "Today" widget, and the Windows app. The "website" means https://monocalendar.app and the files served from it. The "sync server" means the server we run for the optional sync between your devices. The "connector" means the server at https://connect.monocalendar.app that we run so Claude on the web and on the phone can use Mono.

## 2. Accepting these Terms

By using Mono, the website, the sync server or the connector, you agree to these Terms and to the [Acceptable Use Policy](aup.en.md). The [Privacy Policy](privacy.en.md) explains how information is handled. If you do not agree, please do not use Mono.

If you are below the age at which you can enter into an agreement where you live, use Mono only with the permission of a parent or guardian.

## 3. The licence: Mono is free software

Mono's source code is licensed under the GNU General Public License, version 3 or (at your option) any later version ("GPL"). The full text is in the `LICENSE` file and at https://www.gnu.org/licenses/gpl-3.0.html. The source code is available at https://github.com/pr1ludius/mono.

The GPL gives you the freedom to run, study, change and share Mono. Nothing in these Terms narrows any right the GPL gives you. Where these Terms and the GPL both apply to the source code, the GPL prevails.

## 4. The Mono name and icon

The name "Mono" and the Mono icon identify the official app. They are reserved by Pr1ludius and are not licensed under the GPL, as section 7 of the GPL permits. In practice:

- You may refer to Mono truthfully, for example "a fork of Mono" or "imports Mono backups".
- A modified version you publish must have its own name and icon and must not appear official or endorsed by us.
- You may pass on unmodified official builds as they are.

Details are in `NOTICE.md`.

## 5. Free of charge, nothing for sale

Mono is free. There are no paid plans, in-app purchases or advertisements, and we do not sell, rent or trade information about you. We have none to sell: your content stays on your device, and if you turn on sync, it reaches our sync server only in encrypted form that we cannot read.

The GPL lets others charge for copies, but the official Mono is always free at https://monocalendar.app.

## 6. Your content stays yours

Everything you put into Mono belongs to you: events, tasks, calendars, notes and settings ("your content"). We claim no rights in it.

Your content is stored on your device: in your browser's storage for the web version, and in a file on your computer for the macOS and Windows apps. It is not sent to us, unless you turn on sync between your devices. Then your devices also keep an encrypted copy of your calendars, events and tasks on the sync server, which we cannot read. As a result:

- **Keep your own backups.** Browsers can delete website data on their own, for example after a long time without visits, when storage runs low or when you clear your history. Use Settings → Data → Backup regularly.
- **We cannot recover anything.** We have no readable copy of your content.
- **Imports are your responsibility.** Only import files you have the right to use.

### Sync between devices

Sync is optional and stays off until you turn it on in Settings → Data → Sync between devices. The [Privacy Policy](privacy.en.md) explains what it sends and keeps. If you use our sync server:

- **It is provided as is.** It is free. We may limit, change or discontinue it at any time.
- **It has limits.** The sync server keeps one encrypted "box" for each group of paired devices. A box may hold at most 2 MB (the encrypted, compressed calendar). Uploads and new boxes are limited per IP address, and new boxes may be refused when the server is full.
- **It is not a backup.** Your devices keep the calendar; the sync server only helps them stay in step. Keep your own backups. If you lose all your devices and the pairing code, nobody can recover the synced copy.
- **Pair only your own devices.** Whoever has the pairing code, link or QR code can read and change your synced calendar.
- **Do not abuse it.** Use it only to sync Mono between your own devices. Do not store other data on it, flood it or try to get around its limits.

### AI assistants and the connector for Claude

AI assistants are optional and stay off until you set them up in Settings → Data → AI assistants. The [Privacy Policy](privacy.en.md) explains what they receive. If you connect one:

- **You stay in charge.** An assistant acts on your instructions and can add, change and delete events and to-dos. AI makes mistakes: it may misunderstand you or change the wrong thing. Check what it did. Every change shows in Mono at once and can be undone there. We are not responsible for what an assistant does or says.
- **The assistant is someone else's service.** Claude is made by Anthropic, and other assistants by their own companies. Their terms and privacy policies govern your use of them and what Mono gives them. Claude is a trademark of Anthropic, PBC. Mono is an independent app, not affiliated with, endorsed or sponsored by Anthropic.
- **The connector is provided as is.** It is free. We may limit, change or discontinue it at any time. It works only while Mono runs on your computer, and it does not store your calendar.
- **Link only your own Claude.** Whoever types the code Mono shows can use your calendar through their Claude. Keep the code to yourself. You can unlink at any time in Mono.
- **Do not abuse it.** Use the connector only to link your own Mono with your own assistant. Do not try to guess codes, get around its limits, overload it or reach anyone else's Mono.

## 7. Shared links

Mono lets you share a calendar as a link. The link carries a read-only snapshot of the calendar after the "#" sign: its events with their titles, places and notes or, if you choose "Only show when I’m busy", only the times when you are busy. Browsers do not send that part to the website's server, so the calendar is never uploaded to us. Keep in mind:

- Anyone who has the link can read the calendar. Treat it like a document you hand over.
- Email and messaging apps you use to send the link may store it or show a preview.
- We cannot revoke a link, because no copy of it exists on any server. Changes you make later do not appear in links you already sent.
- You are responsible for what you share and for having the right to share it, especially other people's names, addresses or meeting details.
- We do not check links other people make. Add one to your Mono only if you trust the sender.

## 8. Acceptable use

You must follow the [Acceptable Use Policy](aup.en.md). In short, do not use Mono or Mono links to break the law or harm others, do not misuse the sync server or the connector, and do not pass off modified builds as the official app.

## 9. Third-party services

Mono depends on services we do not control:

- The website is hosted by Cloudflare, Inc. (https://www.cloudflare.com/privacypolicy/) under its own terms and privacy policy.
- Our sync server, which Mono uses only if you turn on sync, is hosted by Cloudflare, Inc. (https://www.cloudflare.com/privacypolicy/) under its own terms and privacy policy. A sync server run by someone else, whose address you enter in the app, is not ours.
- The connector, which Mono uses only if you link Claude, and the server the desktop apps get updates from are hosted by Cloudflare, Inc. (https://www.cloudflare.com/privacypolicy/) under its own terms and privacy policy.
- AI assistants you connect are services of their providers under their own terms, for Claude those of Anthropic (https://www.anthropic.com/legal/consumer-terms). Mono only answers what they ask.
- Your browser and operating system store data, show notifications and install the web app under their own terms.
- Calendar files and task lists you import may come from other services. Mono reads them on your device and is not affiliated with those services.
- Mono is built with open-source components, each under its own licence.

Except where the law says otherwise, we are not responsible for these services.

## 10. Updates and changes to Mono

We may change or remove features, or stop working on Mono, at any time. The web version updates when you open it while online. The desktop apps look for a new version once a day unless you turn that off, and you choose when to install it. Older versions keep running, but we may stop fixing them. Your data and installed app keep working even if the website or the sync server goes away.

## 11. Changes to these Terms

We may update these Terms. The new version will be posted on the website and in the source repository with a new effective date. Mono has no accounts, so we cannot notify you personally; we will point out significant changes on the website or in the release notes. If you keep using Mono after a change takes effect, you accept the updated Terms. If you do not accept them, stop using Mono. Your GPL rights in copies you already have are not affected.

## 12. No warranty

Mono is free and is provided **"as is" and "as available"**, without warranties of any kind, express or implied (including merchantability, fitness for a particular purpose and non-infringement), to the fullest extent permitted by law. We do not promise that Mono will be free of errors, that reminders will always arrive on time, that sync or the connector will always work, that an AI assistant will do what you meant, that every import will be perfect or that no data will be lost. Do not rely on Mono alone where a missed reminder could cause serious harm, such as medication, legal or financial deadlines, or safety matters. Sections 15 and 16 of the GPL also apply.

## 13. Limitation of liability

To the extent permitted by law, Pr1ludius and Mono's contributors are not liable for indirect, incidental, special or consequential losses arising from using, or being unable to use, Mono or the website, including lost data, missed appointments and lost profits. Where liability cannot be excluded but can be limited, our total liability is limited to EUR 50.

Nothing in these Terms limits liability that the law does not allow to be limited, such as liability for intentional misconduct, gross negligence, or death or personal injury caused by negligence. If you are a consumer, you keep the rights that consumer law gives you and that cannot be waived.

## 14. Ending use

You can stop using Mono at any time. To remove your content, use Settings → Data → Erase all data, which deletes your calendars, events and tasks. To remove everything, settings included, delete the website's data in your browser or the `Mono` folder on your computer (see section 10 of the Privacy Policy); uninstalling the app leaves that folder in place. If sync is on, turn it off on every device: the synced copy is then deleted automatically after 180 days, as the Privacy Policy explains. If you linked Claude, press Unlink in Mono. We may block access to the website, the sync server or the connector for anyone who abuses them or breaks these Terms or the Acceptable Use Policy. Your rights under the GPL end only as section 8 of the GPL provides. Sections 6, 12, 13 and 15 continue to apply after you stop using Mono.

## 15. Governing law and disputes

These Terms are governed by the laws of Belgium, without regard to its conflict-of-law rules, and disputes go to its courts. If you are a consumer, you keep the protection of the mandatory laws of the country where you live and may bring a claim in your local courts where the law allows. Please contact us first: most problems can be solved by email.

## 16. General

If part of these Terms is unenforceable, the rest still applies. Not enforcing a provision right away does not waive it. These Terms, the Acceptable Use Policy, the Privacy Policy and the GPL are the whole agreement between you and us about Mono. If a translation differs from the English version, the English version prevails, unless the law where you live requires otherwise.

## 17. Contact

Pr1ludius\
Email: hello@monocalendar.app\
Website: https://monocalendar.app
