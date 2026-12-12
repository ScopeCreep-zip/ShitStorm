{
  stationModule,
  demoProfile,
  ...
}:

# Encrypted backup and restore (06 "State and recovery"): the daily backup
# unit writes an age-encrypted consistent copy of the newsroom database; a
# tampered copy is refused; the good copy restores into a fresh state
# directory, from which the newsroom republishes the same revision.
{
  name = "station-restore";

  nodes.machine =
    { lib, pkgs, ... }:
    {
      imports = [
        stationModule
        demoProfile
      ];
      services.station.backup.ageRecipients = [ (lib.fileContents ./backup-test-recipient.txt) ];
      virtualisation = {
        cores = 2;
        memorySize = 3072;
        vlans = [ ];
      };
      environment.systemPackages = [
        pkgs.age
        pkgs.jq
        pkgs.sqlite
      ];
      environment.etc = {
        "station-test/identity.txt".source = ./backup-test-identity.txt;
        "station-test/restore.sh".source = ../../deploy/station-sqlite-restore.sh;
      };
    };

  testScript = ''
    state = "/var/lib/station"
    restore = "bash /etc/station-test/restore.sh"
    identity = "/etc/station-test/identity.txt"

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.wait_for_file(f"{state}/publication/current.json", timeout=3600)
    revision = machine.succeed(f"jq -r .revision {state}/publication/current.json").strip()

    with subtest("the backup is a consistent, encrypted copy"):
        machine.succeed("systemctl start station-sqlite-backup.service")
        backup = machine.succeed(f"ls {state}/backup/newsroom-*.sqlite.age").strip()
        assert "\n" not in backup, backup
        machine.fail(f"ls {state}/backup/*.sqlite")
        machine.fail(f"grep -c 'SQLite format 3' {backup}")
        assert machine.succeed(f"stat -c '%U %a' {backup}").strip() == "station-newsroom 600"

    with subtest("a tampered backup is refused"):
        machine.succeed(f"cp {backup} /root/tampered.sqlite.age")
        machine.succeed("printf 'x' | dd of=/root/tampered.sqlite.age bs=1 seek=400 conv=notrunc")
        machine.succeed("install -d -o root -m 0700 /root/scratch/newsroom")
        machine.fail(f"{restore} /root/tampered.sqlite.age /root/scratch {identity}")
        machine.fail("test -e /root/scratch/newsroom/newsroom.sqlite")

    with subtest("the backup restores into a fresh state directory"):
        machine.succeed(f"cp {backup} /root/good.sqlite.age")
        machine.succeed("systemctl stop station.target station-synthetic-feed.timer")
        machine.succeed(f"mv {state} {state}.lost")
        machine.succeed("systemd-tmpfiles --create")
        machine.succeed(f"age --decrypt --identity {identity} --output /root/expected.sqlite /root/good.sqlite.age")
        receipts = "sqlite3 -readonly {} 'SELECT count(*) FROM receipts'"
        expected = int(machine.succeed(receipts.format("/root/expected.sqlite")).strip())
        assert expected > 0, "the backup holds no receipts"
        machine.succeed(f"{restore} /root/good.sqlite.age {state} {identity}")
        machine.fail(f"{restore} /root/good.sqlite.age {state} {identity}")
        restored = f"{state}/newsroom/newsroom.sqlite"
        assert int(machine.succeed(receipts.format(restored)).strip()) == expected
        assert machine.succeed(f"stat -c '%U %a' {restored}").strip() == "station-newsroom 600"
        machine.succeed("systemctl start station-newsroom.service")
        try:
            machine.wait_until_succeeds(
                f"test \"$(jq -r .revision {state}/publication/current.json)\" -ge {revision}",
                timeout=900,
            )
        except Exception:
            print(machine.execute("journalctl -b -u station-newsroom.service -n 40 --no-pager; ls -la /var/lib/station/control /var/lib/station/publication; df -h /var/lib/station")[1])
            raise
        machine.succeed("systemctl is-active station-newsroom.service")
  '';
}
